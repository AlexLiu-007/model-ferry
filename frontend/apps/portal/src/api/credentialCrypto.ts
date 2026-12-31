import {
  createCredentialCrypto,
  CredentialCryptoError,
  type CredentialChallenge,
  type CredentialEnvelope
} from '@model-ferry/shared-http';
import { httpClient } from './http';

export type CredentialPurpose =
  | 'tenant_register'
  | 'member_register'
  | 'portal_login'
  | 'change_password';

export { CredentialCryptoError };
export type { CredentialChallenge, CredentialEnvelope };

const crypto = createCredentialCrypto(httpClient, '/api/portal/v1/auth');

export const getCredentialChallenge = (
  purpose: CredentialPurpose
): Promise<CredentialChallenge> => crypto.getCredentialChallenge(purpose);

export const encryptCredential = (
  payload: Record<string, string>,
  purpose: CredentialPurpose
): Promise<CredentialEnvelope> => crypto.encryptCredential(payload, purpose);
