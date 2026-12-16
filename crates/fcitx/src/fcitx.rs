use std::sync::{Mutex, OnceLock};

use zbus::{block_on, proxy, Connection};

const ACTIVE_STATE: i32 = 2;

#[proxy(
    interface = "org.fcitx.Fcitx.Controller1",
    default_service = "org.fcitx.Fcitx5",
    default_path = "/controller"
)]
trait Controller {
    fn state(&self) -> zbus::Result<i32>;
    fn current_input_method(&self) -> zbus::Result<String>;
    fn activate(&self) -> zbus::Result<()>;
    fn deactivate(&self) -> zbus::Result<()>;

    #[zbus(name = "SetCurrentIM")]
    fn set_current_im(&self, name: &str) -> zbus::Result<()>;
}

#[derive(Default)]
struct SavedState {
    active: bool,
    input_method: Option<String>,
}

static INSERT_STATE: OnceLock<Mutex<SavedState>> = OnceLock::new();
static EXTERNAL_STATE: OnceLock<Mutex<SavedState>> = OnceLock::new();

pub fn fcitx_save() {
    save_state(&INSERT_STATE);
}

pub fn fcitx_save_external() {
    save_state(&EXTERNAL_STATE);
}

pub fn fcitx_save_and_close() {
    fcitx_save();
    fcitx_close();
}

pub fn fcitx_close() {
    fcitx_deactivate();
}

pub fn fcitx_deactivate() {
    block_on(async {
        if let Some(proxy) = connect().await {
            let _ = proxy.deactivate().await;
        }
    });
}

pub fn fcitx_restore() {
    restore_state(&INSERT_STATE);
}

pub fn fcitx_restore_external() {
    restore_state(&EXTERNAL_STATE);
}

pub fn fcitx_get_name() -> String {
    get_current_input_method_name()
}

fn save_state(state_store: &'static OnceLock<Mutex<SavedState>>) {
    block_on(async {
        let Some(proxy) = connect().await else {
            return;
        };

        let state = proxy.state().await.unwrap_or_default();
        let input_method = proxy.current_input_method().await.ok();
        let saved_state = state_store.get_or_init(|| Mutex::new(SavedState::default()));

        if let Ok(mut saved_state) = saved_state.lock() {
            saved_state.active = state == ACTIVE_STATE;
            saved_state.input_method = input_method.filter(|name| !name.is_empty());
        }
    });
}

fn restore_state(state_store: &'static OnceLock<Mutex<SavedState>>) {
    let (active, input_method) = {
        let saved_state = state_store.get_or_init(|| Mutex::new(SavedState::default()));
        let Ok(saved_state) = saved_state.lock() else {
            return;
        };
        (saved_state.active, saved_state.input_method.clone())
    };

    if !active {
        return;
    }

    block_on(async {
        let Some(proxy) = connect().await else {
            return;
        };

        if let Some(input_method) = input_method.as_deref() {
            let _ = proxy.set_current_im(input_method).await;
        } else {
            let _ = proxy.activate().await;
        }
    });
}

fn get_current_input_method_name() -> String {
    block_on(async {
        let proxy = connect().await?;
        proxy.current_input_method().await.ok()
    })
    .unwrap_or_else(|| "keyboard-us".to_string())
}

async fn connect() -> Option<ControllerProxy<'static>> {
    if should_skip() {
        return None;
    }

    let connection = Connection::session().await.ok()?;
    ControllerProxy::new(&connection).await.ok()
}

pub fn should_skip() -> bool {
    let graphical =
        std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
    if !graphical {
        return true;
    }

    let ssh = std::env::var_os("SSH_TTY").is_some() || std::env::var_os("SSH_CONNECTION").is_some();
    let zellij = std::env::var_os("ZELLIJ").is_some();
    ssh && !zellij
}

#[cfg(test)]
mod tests {
    // use super::*;

    #[test]
    fn it_works() {}
}
