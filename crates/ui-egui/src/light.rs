//! What a renderer of light is given of the 3D view (`bimcraft_core::feed`): the host asks for it, as it asks for the model's
//! changes, and hands it on. The window draws nothing of it.

use bimcraft_core::feed::Feeder;

use crate::BimApp;

impl BimApp {
    /// What the 3D view shows now, in place of what was given last: everything with `whole` or the first time, else what
    /// changed. None while the view has no scene of the model as it is now (it is being made: ask again), and where nothing
    /// changed since.
    pub fn light_feed(&mut self, whole: bool) -> Result<Option<Vec<u8>>, String> {
        let Some((model, scene)) = self.orbit.scene.clone() else { return Ok(None) };
        let view = self.orbit.of_view();
        let given = &mut self.orbit.given;
        if !whole && given.1.as_ref().is_some_and(|m| std::sync::Arc::ptr_eq(m, &model)) {
            return Ok(None);
        }
        if whole {
            given.0 = Feeder::default();
        }
        let feed = given.0.next(&model, &scene, &crate::orbit::look_of(&model, view))?;
        given.1 = Some(model);
        self.orbit.given_at = Some(web_time::Instant::now());
        Ok(Some(feed.bytes))
    }
}
