use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

pub mod error;
#[cfg(mobile)]
mod mobile;
#[cfg(mobile)]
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
