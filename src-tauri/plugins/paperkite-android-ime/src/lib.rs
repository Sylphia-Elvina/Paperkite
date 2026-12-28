use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
const ANDROID_PLUGIN_PACKAGE: &str = "io.paperkite.ime";
#[cfg(target_os = "android")]
const ANDROID_PLUGIN_CLASS: &str = "PaperkiteAndroidImePlugin";

/// Initializes the standalone Android WindowInsets IME bridge plugin.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("paperkite-android-ime")
        .setup(|_app, api| {
            #[cfg(target_os = "android")]
            {
                let _handle =
                    api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, ANDROID_PLUGIN_CLASS)?;
            }
            #[cfg(not(target_os = "android"))]
            let _ = api;
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::plugin::Plugin;

    #[test]
    fn plugin_init_registers_expected_name() {
        let plugin = init::<tauri::Wry>();
        assert_eq!(plugin.name(), "paperkite-android-ime");
    }
}
