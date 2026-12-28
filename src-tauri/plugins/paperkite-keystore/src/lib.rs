use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

pub mod error;
#[cfg(mobile)]
mod mobile;
#[cfg(any(mobile, test))]
mod models;

pub use error::{Error, Result};

/// Initializes the Paperkite Android Keystore plugin.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("paperkite-keystore")
        .setup(|app, api| {
            #[cfg(mobile)]
            mobile::init(app, api)?;
            #[cfg(not(mobile))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

pub fn set_password(account: &str, password: &str) -> Result<()> {
    #[cfg(mobile)]
    {
        mobile::set_password(account, password)
    }
    #[cfg(not(mobile))]
    {
        let _ = (account, password);
        Err(Error::Message("Android Keystore 仅在移动端可用".into()))
    }
}

pub fn get_password(account: &str) -> Result<Option<String>> {
    #[cfg(mobile)]
    {
        mobile::get_password(account)
    }
    #[cfg(not(mobile))]
    {
        let _ = account;
        Ok(None)
    }
}

pub fn delete_password(account: &str) -> Result<()> {
    #[cfg(mobile)]
    {
        mobile::delete_password(account)
    }
    #[cfg(not(mobile))]
    {
        let _ = account;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_serializes_as_message_string() {
        let err = Error::Message("凭证库不可用".into());
        let json = serde_json::to_string(&err).expect("serialize error");
        assert_eq!(json, "\"凭证库不可用\"");
    }

    #[test]
    fn request_and_response_models_round_trip() {
        let req = models::SetPasswordRequest {
            account: "writer@https://dav.example.com",
            password: "secret",
        };
        let req_json = serde_json::to_string(&req).expect("serialize request");
        assert!(req_json.contains("\"account\":\"writer@https://dav.example.com\""));
        assert!(req_json.contains("\"password\":\"secret\""));

        let acct = models::AccountRequest {
            account: "writer@https://dav.example.com",
        };
        let acct_json = serde_json::to_string(&acct).expect("serialize account");
        assert!(acct_json.contains("\"account\":\"writer@https://dav.example.com\""));

        let resp: models::GetPasswordResponse =
            serde_json::from_str("{\"password\":\"secret\"}").expect("deserialize resp");
        assert_eq!(resp.password.as_deref(), Some("secret"));

        let empty_resp: models::GetPasswordResponse =
            serde_json::from_str("{}").expect("deserialize empty resp");
        assert_eq!(empty_resp.password, None);

        let ack: models::AckResponse =
            serde_json::from_str("{\"ok\":true}").expect("deserialize ack");
        assert_eq!(ack.ok, Some(true));
    }

    #[cfg(not(mobile))]
    #[test]
    fn desktop_host_stubs_behave_safely() {
        assert!(set_password("acct", "pwd").is_err());
        assert_eq!(get_password("acct").expect("host get_password"), None);
        assert!(delete_password("acct").is_ok());
    }
}
