use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use tauri::{
    plugin::{PluginApi, PluginHandle},
    AppHandle, Runtime,
};

use crate::error::{Error, Result};
use crate::models::{AccountRequest, AckResponse, GetPasswordResponse, SetPasswordRequest};

const ANDROID_PLUGIN_PACKAGE: &str = "io.paperkite.keystore";
const ANDROID_PLUGIN_CLASS: &str = "PaperkiteKeystorePlugin";

trait KeystoreBridge: Send + Sync {
    fn set_password(&self, account: &str, password: &str) -> Result<()>;
    fn get_password(&self, account: &str) -> Result<Option<String>>;
    fn delete_password(&self, account: &str) -> Result<()>;
}

struct AndroidKeystoreBridge<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> KeystoreBridge for AndroidKeystoreBridge<R> {
    fn set_password(&self, account: &str, password: &str) -> Result<()> {
        let _: AckResponse = self
            .0
            .run_mobile_plugin("setPassword", SetPasswordRequest { account, password })?;
        Ok(())
    }

    fn get_password(&self, account: &str) -> Result<Option<String>> {
        let resp: GetPasswordResponse = self
            .0
            .run_mobile_plugin("getPassword", AccountRequest { account })?;
        Ok(resp.password)
    }

    fn delete_password(&self, account: &str) -> Result<()> {
        let _: AckResponse = self
            .0
            .run_mobile_plugin("deletePassword", AccountRequest { account })?;
        Ok(())
    }
}

static GLOBAL_BRIDGE: OnceLock<Box<dyn KeystoreBridge>> = OnceLock::new();

pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    api: PluginApi<R, C>,
) -> Result<()> {
    #[cfg(target_os = "android")]
    {
        let handle = api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, ANDROID_PLUGIN_CLASS)?;
        let _ = GLOBAL_BRIDGE.set(Box::new(AndroidKeystoreBridge(handle)));
    }
    #[cfg(not(target_os = "android"))]
    let _ = api;
    Ok(())
}

fn bridge() -> Result<&'static dyn KeystoreBridge> {
    GLOBAL_BRIDGE
        .get()
        .map(|b| b.as_ref())
        .ok_or_else(|| Error::Message("Android Keystore 插件尚未完成初始化".into()))
}

pub fn set_password(account: &str, password: &str) -> Result<()> {
    bridge()?.set_password(account, password)
}

pub fn get_password(account: &str) -> Result<Option<String>> {
    bridge()?.get_password(account)
}

pub fn delete_password(account: &str) -> Result<()> {
    bridge()?.delete_password(account)
}
