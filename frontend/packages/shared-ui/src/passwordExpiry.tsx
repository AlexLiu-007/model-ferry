export interface PasswordExpiryInfo {
  expires_at: string;
  days_remaining: number;
  expired: boolean;
  reminder_due: boolean;
  must_change: boolean;
  change_required: boolean;
}
