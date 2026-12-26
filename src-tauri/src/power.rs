use starship_battery::{Manager, State};

/// True when the machine has a battery and is currently draining it.
/// Desktops without a battery always return false.
pub fn on_battery() -> bool {
    let Ok(manager) = Manager::new() else {
        return false;
    };
    let Ok(batteries) = manager.batteries() else {
        return false;
    };
    batteries
        .flatten()
        .any(|battery| battery.state() == State::Discharging)
}
