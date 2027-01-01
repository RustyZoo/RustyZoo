//! Eating (goals 11.4): the search for a place to eat (0x6b) and eating standing (0x6d).

use super::super::super::Cx;

impl Cx<'_, '_> {
    /// 0x6b check done (goals 11.4): the nearest building where the guest can eat; done either way.
    pub(in crate::goal) fn eat_check_done(&mut self) {
        let Some(k) = crate::guest::keys(self.world, self.ctx.cat, self.at) else {
            return;
        };
        let found = self.nearest("eat", i64::from(k.search_radius), false);
        if let Some(g) = self.guest() {
            g.building = found.unwrap_or(0);
        }
        self.record().done = true;
    }

    /// 0x6b complete: with a place to eat the guest goes there; else it stands to eat. The 0x66 the
    /// step sets is done before its first update, so it completes where the guest stands and the
    /// whole way is walked in 0x67 (goals 11.4.1).
    pub(in crate::goal) fn eat_done(&mut self) {
        let b = self.target().0;
        if b != 0 && self.head_for(b, "eat") {
            self.record().done = true;
            return;
        }
        self.reset();
        if let Some(g) = self.guest() {
            g.stand = true;
        }
    }

    /// 0x6d init (goals 11.4): the guest eats the first food item it holds, standing.
    pub(in crate::goal) fn eating_init(&mut self) -> bool {
        let Some(item) = self.guest().and_then(|g| g.items[0]) else {
            return false;
        };
        self.consume(item);
        self.start_set("bEatStanding", false)
    }
}
