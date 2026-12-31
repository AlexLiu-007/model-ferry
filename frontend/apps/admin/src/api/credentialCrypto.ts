import {
  createCredentialCrypto,
  CredentialCryptoError,
  type CredentialChallenge,
  type CredentialEnvelope
} from '@model-ferry/shared-http';
import { httpClient } from './http';

export type CredentialPurpose =
  | 'login'
  | 'change_password'
  | 'admin_create'
  | 'admin_reset';

export { CredentialCryptoError };
export type { CredentialChallenge, CredentialEnvelope };

const crypto = createCredentialCrypto(httpClient, '/api/admin/v1/auth');

export const getCredentialChallenge = (
  purpose: CredentialPurpose
): Promise<CredentialChallenge> => crypto.getCredentialChallenge(purpose);

export const encryptCredential = (
  payload: Record<string, string>,
  purpose: CredentialPurpose
): Promise<CredentialEnvelope> => crypto.encryptCredential(payload, purpose);
