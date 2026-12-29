use chrono::{DateTime, TimeDelta, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

pub const JWT_ISSUER: &str = "model-ferry";
pub const ADMIN_ROLES: [&str; 4] = ["admin", "super_admin", "operations", "finance"];
pub const PORTAL_ROLES: [&str; 2] = ["owner", "member"];

pub fn admin_role_allowed(role: &str) -> bool {
    ADMIN_ROLES.contains(&role)
}

pub fn portal_role_allowed(role: &str) -> bool {
    PORTAL_ROLES.contains(&role)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub jti: String,
    pub role: String,
    pub iat: usize,
    pub exp: usize,
    pub iss: String,
}

#[derive(Debug, Error)]
pub enum TokenError {
    #[error("token encoding failed")]
    Encode(#[source] jsonwebtoken::errors::Error),
    #[error("invalid token")]
    Invalid(#[source] jsonwebtoken::errors::Error),
    #[error("token lifetime is out of range")]
    InvalidLifetime,
}

pub struct IssuedToken {
    pub token: String,
    pub claims: Claims,
    pub expires_at: DateTime<Utc>,
}

pub struct TokenIssuer {
    secret: String,
    ttl_seconds: u64,
}

impl TokenIssuer {
    pub fn new(secret: String, ttl_seconds: u64) -> Self {
        Self {
            secret,
            ttl_seconds,
        }
    }

    pub fn ttl_seconds(&self) -> u64 {
        self.ttl_seconds
    }

    pub fn issue(&self, user_id: Uuid, role: &str) -> Result<IssuedToken, TokenError> {
        self.issue_at(user_id, role, Utc::now())
    }

    fn issue_at(
        &self,
        user_id: Uuid,
        role: &str,
        now: DateTime<Utc>,
    ) -> Result<IssuedToken, TokenError> {
        let ttl = i64::try_from(self.ttl_seconds).map_err(|_| TokenError::InvalidLifetime)?;
        let lifetime = TimeDelta::try_seconds(ttl).ok_or(TokenError::InvalidLifetime)?;
        let expires_at = now
            .checked_add_signed(lifetime)
            .ok_or(TokenError::InvalidLifetime)?;
        let iat = usize::try_from(now.timestamp()).map_err(|_| TokenError::InvalidLifetime)?;
        let exp =
            usize::try_from(expires_at.timestamp()).map_err(|_| TokenError::InvalidLifetime)?;
        let claims = Claims {
            sub: user_id.to_string(),
            jti: Uuid::new_v4().to_string(),
            role: role.to_owned(),
            iat,
            exp,
            iss: JWT_ISSUER.to_owned(),
        };
        let token = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(self.secret.as_bytes()),
        )
        .map_err(TokenError::Encode)?;
        Ok(IssuedToken {
            token,
            claims,
            expires_at,
        })
    }

    pub fn validate(&self, token: &str) -> Result<Claims, TokenError> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        validation.validate_exp = true;
        validation.set_issuer(&[JWT_ISSUER]);
        validation.set_required_spec_claims(&["sub", "jti", "role", "iat", "exp", "iss"]);
        decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &validation,
        )
        .map(|data| data.claims)
        .map_err(TokenError::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwt_round_trip_rejects_expired_and_tampered_tokens() {
        let issuer = TokenIssuer::new("test-only-jwt-secret-0123456789abcdef".to_owned(), 28_800);
        let user_id = Uuid::new_v4();
        let issued = issuer.issue(user_id, "admin").expect("issue token");
        assert_eq!(issued.token.split('.').count(), 3);
        assert_eq!(issued.claims.iss, JWT_ISSUER);
        assert_eq!(issued.claims.sub, user_id.to_string());
        assert_eq!(issued.claims.role, "admin");
        assert_eq!(
            i64::try_from(issued.claims.exp).expect("exp fits"),
            i64::try_from(issued.claims.iat).expect("iat fits") + 28_800
        );
        assert_eq!(
            issuer.validate(&issued.token).expect("valid token"),
            issued.claims
        );

        let mut segments: Vec<String> = issued.token.split('.').map(str::to_owned).collect();
        let replacement = if segments[2].starts_with('A') {
            'B'
        } else {
            'A'
        };
        segments[2].replace_range(0..1, &replacement.to_string());
        let tampered = segments.join(".");
        assert!(matches!(
            issuer.validate(&tampered),
            Err(TokenError::Invalid(_))
        ));

        let other = TokenIssuer::new("another-test-secret-0123456789abcdef".to_owned(), 28_800);
        assert!(matches!(
            other.validate(&issued.token),
            Err(TokenError::Invalid(_))
        ));

        let short_lived = TokenIssuer::new("test-only-jwt-secret-0123456789abcdef".to_owned(), 1);
        let expired = short_lived
            .issue_at(user_id, "admin", Utc::now() - TimeDelta::seconds(20))
            .expect("issue expired token");
        assert!(matches!(
            short_lived.validate(&expired.token),
            Err(TokenError::Invalid(_))
        ));
    }

    #[test]
    fn admin_and_portal_role_allowlists_are_disjoint() {
        for role in ADMIN_ROLES {
            assert!(admin_role_allowed(role));
            assert!(!portal_role_allowed(role));
        }
        for role in PORTAL_ROLES {
            assert!(portal_role_allowed(role));
            assert!(!admin_role_allowed(role));
        }
        assert!(!admin_role_allowed("superadmin"));
        assert!(!portal_role_allowed("super_admin"));
        assert!(!admin_role_allowed("owner"));
        assert!(!portal_role_allowed(""));
    }
}
