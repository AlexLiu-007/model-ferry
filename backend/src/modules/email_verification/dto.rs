use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailCodePurpose {
    TenantRegister,
    MemberRegister,
}

impl EmailCodePurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TenantRegister => "tenant_register",
            Self::MemberRegister => "member_register",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "tenant_register" => Some(Self::TenantRegister),
            "member_register" => Some(Self::MemberRegister),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendEmailCodeRequest {
    pub purpose: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Serialize)]
pub struct SendEmailCodeResponse {
    pub expires_in: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dev_code: Option<String>,
}
