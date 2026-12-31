import type { HttpClient } from './index';

export interface CredentialChallenge {
  challenge_id: string;
  key_id: string;
  algorithm: string;
  public_key_jwk: JsonWebKey;
  expires_at: string;
}

export interface CredentialEnvelope {
  challenge_id: string;
  key_id: string;
  encrypted_key: string;
  iv: string;
  ciphertext: string;
}

const ALGORITHM = 'RSA-OAEP-256+A256GCM';
const AES_IV_BYTES = 12;

export class CredentialCryptoError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'CredentialCryptoError';
  }
}

const requireSubtle = (): SubtleCrypto => {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new CredentialCryptoError(
      '当前浏览器环境不支持安全凭证加密，请使用 HTTPS 或 localhost 访问'
    );
  }
  return subtle;
};

const base64Url = (buffer: ArrayBuffer | Uint8Array): string => {
  const bytes = buffer instanceof Uint8Array ? buffer : new Uint8Array(buffer);
  let binary = '';
  for (const byte of bytes) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary)
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
};

export const createCredentialCrypto = (
  client: HttpClient,
  authPath: string
) => {
  const getCredentialChallenge = (
    purpose: string
  ): Promise<CredentialChallenge> =>
    client.request<CredentialChallenge>(
      `${authPath}/credential-challenge?purpose=${encodeURIComponent(purpose)}`
    );

  const encryptCredential = async (
    payload: Record<string, string>,
    purpose: string
  ): Promise<CredentialEnvelope> => {
    const subtle = requireSubtle();
    const challenge = await getCredentialChallenge(purpose);
    if (challenge.algorithm !== ALGORITHM) {
      throw new CredentialCryptoError('服务端凭证加密算法不受支持');
    }
    const rsaKey = await subtle.importKey(
      'jwk',
      challenge.public_key_jwk,
      { name: 'RSA-OAEP', hash: 'SHA-256' },
      false,
      ['encrypt']
    );
    const aesKey = await subtle.generateKey(
      { name: 'AES-GCM', length: 256 },
      true,
      ['encrypt']
    );
    const iv = globalThis.crypto.getRandomValues(new Uint8Array(AES_IV_BYTES));
    const additionalData = new TextEncoder().encode(challenge.challenge_id);
    const plaintext = new TextEncoder().encode(JSON.stringify(payload));
    const ciphertext = await subtle.encrypt(
      { name: 'AES-GCM', iv, additionalData },
      aesKey,
      plaintext
    );
    const rawAesKey = await subtle.exportKey('raw', aesKey);
    const encryptedKey = await subtle.encrypt(
      { name: 'RSA-OAEP' },
      rsaKey,
      rawAesKey
    );
    return {
      challenge_id: challenge.challenge_id,
      key_id: challenge.key_id,
      encrypted_key: base64Url(encryptedKey),
      iv: base64Url(iv),
      ciphertext: base64Url(ciphertext)
    };
  };

  return { getCredentialChallenge, encryptCredential };
};
