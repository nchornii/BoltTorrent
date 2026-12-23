//! The engine side of I2P (`crate::i2p`): Intake's I2P settings and what its SAM session is
//! doing. Intake's session gets them in `intake_options`; Air never does.

use super::*;
use crate::i2p::{I2pSettings, I2pState, I2pView};

impl Engine {
    /// Intake's I2P settings and the SAM session's state.
    pub fn i2p(&self) -> I2pView {
        let sh = &self.shared;
        let settings = sh.store.lock().settings.i2p.clone();
        let state = match sh.session(Kind::Intake).and_then(|s| s.i2p_status()) {
            Some(st) => I2pState {
                active: true,
                connected: st.connected,
                b32: st.b32,
                version: st.version,
                error: st.error,
            },
            None => I2pState::default(),
        };
        I2pView { settings, state }
    }

    /// Saves the I2P settings; Intake's session is built again with them (downloads go on
    /// from where they were).
    pub fn set_i2p(&self, settings: I2pSettings) -> Answer<()> {
        self.run(|sh| async move { sh.set_i2p(settings).await })
    }
}

impl Shared {
    async fn set_i2p(self: &Arc<Self>, mut next: I2pSettings) -> anyhow::Result<()> {
        next.sam_host = next.sam_host.trim().to_owned();
        next.validate()?;
        let _options = self.options_lock.lock().await;
        let _guard = self.lock_open().await?;
        let before = self.store.lock().settings.i2p.clone();
        if before == next {
            return Ok(());
        }
        self.edit_settings(|s| {
            s.i2p = next.clone();
            Ok(())
        })?;
        // While I2P stays off, nothing of it is in the session.
        if before.enabled || next.enabled {
            self.restart_session(Kind::Intake, "Changing the I2P settings")
                .await;
        }
        self.publish();
        Ok(())
    }
}
