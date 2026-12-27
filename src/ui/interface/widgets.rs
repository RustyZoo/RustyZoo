//! Scroll bars, list boxes and text fields at work: what the mouse and the keys do to them, and
//! what the game's code sets and reads (ui layout 4.5, 4.7, 4.8, 7.8, 7.9).
//!
//! A scroll bar that a text or a list names scrolls its owner, and the owner keeps the bar's
//! range and position; a bar with no owner only tells where it is. Every change of position is
//! an `Action::Scroll` and a `scroll` line of the log.

mod bar;

use super::{Action, Interface};
use crate::app::Key;
use crate::text::from_cp1252;
use crate::ui::draw::{Strings, element_text};
use crate::ui::graph::{Point, Style as GraphStyle};
use crate::ui::layout::{
    DIRTY, DISABLED, FOCUSED, HIDDEN, Kind, Picture, READ_ONLY, SELECT_ON_KEYS, SELECTED,
    TAKES_FOCUS,
};
use crate::ui::widgets::{Bar, Caret, EditKey, Edited, Heights, Limits, ListKey, Part, Row, edit};

/// Rows a notch of the wheel scrolls (a notch is 120 units of the original's wheel).
const WHEEL_ROWS: i64 = 2;
/// Milliseconds until a held button, arrow or track page repeats, and between repeats.
pub(super) const REPEAT_FIRST: u64 = 500;
pub(super) const REPEAT: u64 = 30;

/// What lies under a point of a scroll bar.
struct Spot {
    part: Part,
    /// The distance along the bar from its start.
    along: i32,
}

impl Interface {
    // ---- What the game's code sets and reads

    /// Gives the text of a text, a text field or a button; `false` if there is no such element.
    /// A field's caret goes to the end of it, a scrolled text back to its first line.
    pub fn set_text(&mut self, id: i32, text: &[u8]) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.put_text(i, text);
        true
    }

    pub(super) fn put_text(&mut self, i: usize, text: &[u8]) {
        let e = &mut self.tree.elements[i];
        e.text = Some(text.to_vec());
        match &mut e.kind {
            Kind::EditableText(f) => f.caret = Caret::at_end(text.len()),
            Kind::Text(t) => t.top = 0,
            _ => {}
        }
        self.flag(i, DIRTY, true);
        self.sync_owner(i);
    }

    /// Gives an element the colour of its text; `false` if there is no such element.
    pub(crate) fn set_fore_color(&mut self, id: i32, color: crate::ui::layout::Rgb) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.tree.elements[i].look.fore_color = color;
        self.flag(i, DIRTY, true);
        true
    }

    /// The colour of the text of an element.
    pub(crate) fn fore_color(&self, id: i32) -> Option<crate::ui::layout::Rgb> {
        Some(self.tree.elements[self.tree.find(id)?].look.fore_color)
    }

    /// The text of an element as it is shown now; `None` if there is no such element.
    pub(crate) fn text(&self, id: i32) -> Option<Vec<u8>> {
        let e = &self.tree.elements[self.tree.find(id)?];
        Some(element_text(e, &self.strings))
    }

    /// Shows `picture` in the picture element `id`, which takes its size; none hides the element.
    /// `false` if there is no such element.
    pub(crate) fn set_picture(&mut self, id: i32, picture: Option<Picture>) -> bool {
        let Some(i) = self
            .tree
            .find(id)
            .filter(|&i| matches!(self.tree.elements[i].kind, Kind::Image))
        else {
            return false;
        };
        let size = picture.map(|p| self.tree.pictures.size(p));
        let e = &mut self.tree.elements[i];
        match (picture, size) {
            (Some(p), Some((w, h))) => {
                let animated = matches!(p, Picture::Animation(_));
                e.look.animation = if animated { vec![Some(p)] } else { vec![] };
                e.look.normal = (!animated).then_some(p);
                if let Some(placed) = &mut e.placed {
                    (placed.dx, placed.dy) = (w, h);
                }
                e.state &= !HIDDEN;
            }
            _ => e.state |= HIDDEN,
        }
        self.dirty = true;
        true
    }

    /// Makes the image, image set or button `id` show its picture number `n` (an `animation` of the
    /// layout); `false` if there is no such element or it has no such picture.
    pub(crate) fn set_image(&mut self, id: i32, n: usize) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let e = &mut self.tree.elements[i];
        if n >= e.look.animation.len() {
            return false;
        }
        match &mut e.kind {
            Kind::ImageSet(levels) => levels.shown = n,
            Kind::Image | Kind::Button(_) => e.look.shown = n,
            _ => return false,
        }
        self.flag(i, DIRTY, true);
        true
    }

    /// Gives the status bar `id` its value, 0 to 100 (a value outside is held to it when drawn);
    /// `false` if there is no such bar.
    pub(crate) fn set_status(&mut self, id: i32, value: i32) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let Kind::StatusImage(levels) = &mut self.tree.elements[i].kind else {
            return false;
        };
        levels.value = value;
        self.flag(i, DIRTY, true);
        true
    }

    /// Makes the status bar `id` show its picture number `level` whatever its value says (none
    /// gives the picture of the value back); `false` if there is no such bar.
    pub(crate) fn set_level(&mut self, id: i32, level: Option<usize>) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let Kind::StatusImage(levels) = &mut self.tree.elements[i].kind else {
            return false;
        };
        levels.level = level;
        self.flag(i, DIRTY, true);
        true
    }

    /// Gives the button `id` this icon (none removes it); `false` if there is no such element.
    pub(crate) fn set_icon(&mut self, id: i32, icon: Option<Picture>) -> bool {
        self.set_icon_file(id, icon, None, 0)
    }

    /// As [`Interface::set_icon`] for an animated icon shown from sprite file `file` of its set,
    /// centred in the button, at the icon zoom `zoom` of the unit's type (information panels
    /// 4.3.1.1).
    pub fn set_icon_file(
        &mut self,
        id: i32,
        icon: Option<Picture>,
        file: Option<usize>,
        zoom: i32,
    ) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let look = &mut self.tree.elements[i].look;
        (look.icon, look.icon_file, look.icon_zoom) = (icon, file, zoom);
        self.painter.restart_icon(i);
        self.dirty = true;
        true
    }

    /// Moves the element `id` to its alternative position or back; `false` if there is none.
    pub(crate) fn set_alt(&mut self, id: i32, alt: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        if self.tree.elements[i].alt != alt {
            self.tree.elements[i].alt = alt;
            self.dirty = true;
        }
        true
    }

    /// Whether the button `id` is down (selected).
    pub(crate) fn is_down(&self, id: i32) -> bool {
        (self.tree.find(id)).is_some_and(|i| self.tree.elements[i].state & SELECTED != 0)
    }

    /// Puts the button `id` down (selected) or up, as the program has it, without its action;
    /// `false` if there is none.
    pub(crate) fn set_down(&mut self, id: i32, down: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.flag(i, SELECTED, down);
        true
    }

    /// Hides or shows an element on its own; `false` if there is none.
    pub(crate) fn set_hidden(&mut self, id: i32, hidden: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.flag(i, HIDDEN, hidden);
        true
    }

    /// Selects or deselects the button `id` without running its actions, and enables or disables
    /// it; `false` if there is no such element.
    pub(crate) fn set_button(&mut self, id: i32, selected: bool, enabled: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.flag(i, SELECTED, selected);
        self.flag(i, DISABLED, !enabled);
        true
    }

    /// Selects or deselects the button `id` without running its actions and leaving it enabled or
    /// disabled as it is; `false` if there is no such element.
    pub(crate) fn set_selected(&mut self, id: i32, selected: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.flag(i, SELECTED, selected);
        true
    }

    /// Deselects the button `id` if it is selected, telling it as a release would. Whether it was.
    pub(crate) fn deselect_button(&mut self, id: i32) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let was = self.tree.elements[i].state & SELECTED != 0;
        if was {
            self.flag(i, SELECTED, false);
            self.event(format!("deselect {id}"));
        }
        was
    }

    /// Whether the element `id` is enabled.
    pub(crate) fn is_enabled(&self, id: i32) -> bool {
        (self.tree.find(id)).is_some_and(|i| self.tree.elements[i].state & DISABLED == 0)
    }

    /// Enables or disables the element `id`, leaving the rest of its state; `false` if there is
    /// no such element.
    pub(crate) fn set_enabled(&mut self, id: i32, enabled: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        self.flag(i, DISABLED, !enabled);
        true
    }

    /// Limits the text field `id` to `limit` characters (0: no limit); `false` if it is not a
    /// field.
    pub(crate) fn set_char_limit(&mut self, id: i32, limit: i32) -> bool {
        let field = self.tree.find(id).map(|i| &mut self.tree.elements[i].kind);
        match field {
            Some(Kind::EditableText(f)) => {
                f.char_limit = limit;
                true
            }
            _ => false,
        }
    }

    /// Lets the text field `id` take text wider than the field; `false` if it is not a field.
    pub(crate) fn set_wide_text(&mut self, id: i32, wide: bool) -> bool {
        let field = self.tree.find(id).map(|i| &mut self.tree.elements[i].kind);
        match field {
            Some(Kind::EditableText(f)) => {
                f.wide = wide;
                true
            }
            _ => false,
        }
    }

    /// The text resource of the game under this name (empty if there is none).
    pub(crate) fn text_entry(&self, name: &[u8]) -> Vec<u8> {
        Strings::text_entry(&self.strings, name)
    }

    /// Gives a list box its rows. The first row is shown and none is selected. `false` if the
    /// element is not a list box.
    pub fn set_rows(&mut self, id: i32, rows: Vec<Row>) -> bool {
        self.put_rows(id, rows, false)
    }

    /// Like [`Interface::set_rows`], but the first row shown stays where it was, as far as the
    /// new rows allow.
    pub(crate) fn refill_rows(&mut self, id: i32, rows: Vec<Row>) -> bool {
        self.put_rows(id, rows, true)
    }

    /// Replaces the rows of a list box, some of them hidden (`hidden`, the first for the first
    /// row), with row `selected` selected and `top` the first shown row to show, in shown rows, as
    /// far as they allow: no scroll to the selection, no select action. `false` if the element is
    /// not a list box.
    pub(crate) fn fill_rows(
        &mut self,
        id: i32,
        rows: Vec<Row>,
        hidden: Vec<bool>,
        (selected, top): (Option<usize>, usize),
    ) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let Kind::ListBox(list) = &mut self.tree.elements[i].kind else {
            return false;
        };
        let selected = selected.filter(|&r| r < rows.len());
        list.rows = crate::ui::widgets::Rows {
            rows,
            hidden,
            top,
            selected,
            ..Default::default()
        };
        self.flag(i, DIRTY, true);
        self.sync_owner(i);
        true
    }

    /// The first row shown of a list box, in shown rows.
    pub(crate) fn list_top(&self, id: i32) -> usize {
        match self.tree.find(id).map(|i| &self.tree.elements[i].kind) {
            Some(Kind::ListBox(list)) => list.rows.top,
            _ => 0,
        }
    }

    fn put_rows(&mut self, id: i32, rows: Vec<Row>, keep_top: bool) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let Kind::ListBox(list) = &mut self.tree.elements[i].kind else {
            return false;
        };
        let top = if keep_top {
            list.rows.top.min(rows.len().saturating_sub(1))
        } else {
            0
        };
        list.rows = crate::ui::widgets::Rows {
            rows,
            top,
            ..Default::default()
        };
        self.flag(i, DIRTY, true);
        self.sync_owner(i);
        true
    }

    /// Gives a graph its points and the currency symbol its money labels use; `false` if the
    /// element is not a graph. `fixes` rounds the lower bound of its axis down (the fixed build).
    pub(crate) fn set_graph(
        &mut self,
        id: i32,
        points: Vec<Point>,
        symbol: &str,
        fixes: bool,
    ) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let Kind::Graph(g) = &mut self.tree.elements[i].kind else {
            return false;
        };
        if g.points == points && g.symbol == symbol && g.fixes == fixes {
            return true;
        }
        (g.points, g.symbol, g.fixes) = (points, symbol.to_string(), fixes);
        self.flag(i, DIRTY, true);
        true
    }

    /// Switches a graph to line, bar or point; `false` if the element is not a graph.
    pub(crate) fn set_graph_style(&mut self, id: i32, style: GraphStyle) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let Kind::Graph(g) = &mut self.tree.elements[i].kind else {
            return false;
        };
        g.style = style;
        self.flag(i, DIRTY, true);
        true
    }

    /// The style of a graph.
    #[cfg(test)]
    pub(crate) fn graph_style(&self, id: i32) -> Option<GraphStyle> {
        match &self.tree.elements[self.tree.find(id)?].kind {
            Kind::Graph(g) => Some(g.style),
            _ => None,
        }
    }

    /// Gives the rows of a list box the colours of their text (none: the list's own), the first
    /// for the first row; `false` if the element is not a list box.
    pub fn set_row_colors(&mut self, id: i32, colors: Vec<Option<crate::ui::layout::Rgb>>) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let Kind::ListBox(list) = &mut self.tree.elements[i].kind else {
            return false;
        };
        list.rows.colors = colors;
        self.flag(i, DIRTY, true);
        true
    }

    /// Selects a row of a list box, or none, and scrolls to show it. Does not run the select
    /// action. `false` if the element is not a list box or has no such row.
    pub(crate) fn select_row(&mut self, id: i32, row: Option<usize>) -> bool {
        let Some(i) = self.tree.find(id) else {
            return false;
        };
        let fit = self.list_heights(i);
        let Kind::ListBox(list) = &mut self.tree.elements[i].kind else {
            return false;
        };
        if row.is_some_and(|r| r >= list.rows.rows.len()) {
            return false;
        }
        list.rows.selected = row;
        list.rows.show_selection(&fit);
        self.flag(i, DIRTY, true);
        self.sync_owner(i);
        true
    }

    /// The selected row of a list box.
    pub(crate) fn selected_row(&self, id: i32) -> Option<usize> {
        match &self.tree.elements[self.tree.find(id)?].kind {
            Kind::ListBox(list) => list.rows.selected,
            _ => None,
        }
    }

    /// Gives the keyboard focus to a text field or a list box; `false` if the element is not one
    /// or cannot take it.
    pub(crate) fn focus(&mut self, id: i32) -> bool {
        match self.tree.find(id).filter(|&i| self.takes_focus(i)) {
            Some(i) => {
                self.set_focus(Some(i));
                true
            }
            None => false,
        }
    }

    /// Whether the element `id` has the keyboard focus.
    pub(crate) fn has_focus(&self, id: i32) -> bool {
        self.tree
            .find(id)
            .is_some_and(|i| self.tree.elements[i].state & FOCUSED != 0)
    }

    /// Whether a shown text field has the keyboard focus: what a typed character goes to, and
    /// when a system with an on-screen keyboard shows it.
    pub fn text_focus(&self) -> bool {
        self.focused_field().is_some()
    }

    /// The shown text field that has the focus.
    fn focused_field(&self) -> Option<usize> {
        (self.tree.elements.iter()).position(|e| {
            matches!(e.kind, Kind::EditableText(_)) && e.state & (FOCUSED | HIDDEN) == FOCUSED
        })
    }

    /// The rectangle (left, top, width, height, in pixels of the game) of the dialog that holds the
    /// focused text field: the layout around it, else the field itself. A system with an on-screen
    /// keyboard keeps all of it in view.
    pub fn text_focus_area(&self) -> Option<(i32, i32, i32, i32)> {
        let field = self.focused_field()?;
        let layout = (self.tree.elements[field].parent)
            .filter(|&p| matches!(self.tree.elements[p].kind, Kind::Layout));
        Some(self.tree.rect(layout.unwrap_or(field)))
    }

    /// Takes the keyboard focus from the element `id`, if it has it.
    pub(crate) fn unfocus(&mut self, id: i32) {
        if self.has_focus(id) {
            self.set_focus(None);
        }
    }

    // ---- List boxes (4.8)

    /// The row of list `i` under a point of the screen.
    fn list_row_at(&mut self, i: usize, (_, y): (i32, i32)) -> Option<usize> {
        let fit = self.list_heights(i);
        let top = self
            .tree
            .screen(i)
            .1
            .saturating_add(self.tree.elements[i].y_border);
        match &self.tree.elements[i].kind {
            Kind::ListBox(l) => fit.row_at(l.rows.top, y.saturating_sub(top)),
            _ => None,
        }
    }

    fn list_select(&mut self, i: usize, row: Option<usize>) {
        let Kind::ListBox(l) = &mut self.tree.elements[i].kind else {
            return;
        };
        if std::mem::replace(&mut l.rows.selected, row) == row {
            return;
        }
        self.flag(i, DIRTY, true);
        let id = self.id(i);
        let name = row.map_or("none".to_string(), |r| r.to_string());
        self.event(format!("row {id} {name}"));
    }

    /// The select action of a list: its id and the selected row, -1 for none or a disabled one.
    fn list_action(&mut self, i: usize) {
        let Kind::ListBox(l) = &self.tree.elements[i].kind else {
            return;
        };
        let (id, row) = (self.id(i), l.rows.action_value());
        self.event(format!("select {id} {row}"));
        self.actions.push(Action::Row(id, row));
    }

    /// The left button goes down on a list: the row under the pointer is selected, or none
    /// below the last row; with `toggleselect`, pressing the selected row selects none.
    pub(super) fn list_down(&mut self, i: usize, at: (i32, i32)) {
        let row = self.list_row_at(i, at);
        let Kind::ListBox(l) = &self.tree.elements[i].kind else {
            return;
        };
        let row = match l.toggle_select && row == l.rows.selected {
            true => None,
            false => row,
        };
        self.list_select(i, row);
    }

    /// The pointer moves with the button held: the selection follows it.
    pub(super) fn list_dragged(&mut self, i: usize, at: (i32, i32)) {
        let row = self.list_row_at(i, at);
        self.list_select(i, row);
    }

    /// The button goes up after a press on a list: the select action runs.
    pub(super) fn list_up(&mut self, i: usize) {
        self.list_action(i);
    }

    fn list_hover(&mut self, i: usize, at: (i32, i32)) {
        let row = match self.tree.elements[i].state & READ_ONLY {
            0 => self.list_row_at(i, at),
            _ => None,
        };
        let Kind::ListBox(l) = &mut self.tree.elements[i].kind else {
            return;
        };
        if std::mem::replace(&mut l.rows.hover, row) != row {
            self.flag(i, DIRTY, true);
        }
    }

    /// The keys of a focused list; whether it handled the key.
    fn list_key(&mut self, i: usize, key: Key) -> bool {
        let key = match key {
            Key::Up => ListKey::Up,
            Key::Down => ListKey::Down,
            Key::PageUp => ListKey::PageUp,
            Key::PageDown => ListKey::PageDown,
            Key::Home => ListKey::Home,
            Key::End => ListKey::End,
            _ => return false,
        };
        let fit = self.list_heights(i);
        let Kind::ListBox(l) = &mut self.tree.elements[i].kind else {
            return false;
        };
        let (before, top) = (l.rows.selected, l.rows.top);
        l.rows.select_by_key(key, &fit);
        let (after, now) = (l.rows.selected, l.rows.top);
        self.flag(i, DIRTY, true);
        self.sync_owner(i);
        if after != before {
            let id = self.id(i);
            let name = after.map_or("none".to_string(), |r| r.to_string());
            self.event(format!("row {id} {name}"));
        }
        if now != top {
            let shown = self.bar_of(i).unwrap_or(i);
            self.scrolled(shown, now as i64);
        }
        if self.tree.elements[i].state & SELECT_ON_KEYS != 0 {
            self.list_action(i);
        }
        true
    }

    // ---- Text fields (4.5)

    pub(super) fn takes_focus(&self, i: usize) -> bool {
        let e = &self.tree.elements[i];
        e.state & DISABLED == 0
            && (e.state & TAKES_FOCUS != 0
                || matches!(e.kind, Kind::EditableText(_))
                || (matches!(e.kind, Kind::ListBox(_)) && e.state & READ_ONLY == 0))
    }

    /// Moves the keyboard focus to `to` (or to nothing). A field that gets it remembers its text
    /// for Escape and selects all of it, the caret at the end. Whether `to` was not focused
    /// before.
    pub(super) fn set_focus(&mut self, to: Option<usize>) -> bool {
        for i in 0..self.tree.elements.len() {
            if Some(i) != to && self.tree.elements[i].state & FOCUSED != 0 {
                self.flag(i, FOCUSED, false);
                self.flag(i, DIRTY, true);
                let id = self.id(i);
                self.event(format!("unfocus {id}"));
                if matches!(self.tree.elements[i].kind, Kind::EditableText(_)) {
                    self.actions.push(Action::Edited(id));
                }
            }
        }
        let Some(t) = to else { return false };
        if self.tree.elements[t].state & FOCUSED != 0 {
            return false;
        }
        self.flag(t, FOCUSED, true);
        self.flag(t, DIRTY, true);
        let id = self.id(t);
        self.event(format!("focus {id}"));
        if matches!(self.tree.elements[t].kind, Kind::EditableText(_)) {
            let text = self.field_text(t);
            let len = text.len();
            let e = &mut self.tree.elements[t];
            e.text = Some(text.clone());
            if let Kind::EditableText(f) = &mut e.kind {
                f.saved = text;
                f.caret = Caret { at: len, anchor: 0 };
            }
        }
        true
    }

    fn field_text(&self, i: usize) -> Vec<u8> {
        element_text(&self.tree.elements[i], &self.strings)
    }

    /// The byte of a field's text that a point of the screen is nearest to.
    fn caret_at(&mut self, i: usize, text: &[u8], (x, _): (i32, i32)) -> usize {
        let left = self.tree.screen(i).0;
        let Interface {
            tree,
            painter,
            strings,
            ..
        } = self;
        painter.caret_at(&tree.elements[i], &*strings, text, x.saturating_sub(left))
    }

    /// The left button goes down on a field that already has the focus: the caret goes there. (The
    /// press that gives it the focus only selects all of its text.)
    pub(super) fn field_down(&mut self, i: usize, at: (i32, i32), gained: bool) {
        if !gained {
            let text = self.field_text(i);
            let caret = self.caret_at(i, &text, at);
            self.move_caret(i, caret, false);
        }
    }

    /// The pointer moves with the button held on a field: the selection runs from where the
    /// press put the caret to the pointer.
    pub(super) fn field_dragged(&mut self, i: usize, at: (i32, i32)) {
        let text = self.field_text(i);
        let caret = self.caret_at(i, &text, at);
        self.move_caret(i, caret, true);
    }

    fn move_caret(&mut self, i: usize, to: usize, extend: bool) {
        if let Kind::EditableText(f) = &mut self.tree.elements[i].kind {
            let before = f.caret;
            f.caret.at = to;
            if !extend {
                f.caret.anchor = to;
            }
            if f.caret != before {
                self.flag(i, DIRTY, true);
            }
        }
    }

    /// Whether a text does not fit on the line of field `i`, inside its borders.
    fn too_wide(&mut self, i: usize, text: &[u8]) -> bool {
        let Interface {
            tree,
            painter,
            strings,
            ..
        } = self;
        let e = &tree.elements[i];
        let room = e.placed.map_or(0, |p| p.dx) - e.x_border.saturating_mul(2);
        painter.text_width(e, &*strings, text) > room
    }

    /// Tells the log what a field holds now.
    fn field_changed(&mut self, i: usize) {
        self.flag(i, DIRTY, true);
        let id = self.id(i);
        let text: String = self.field_text(i).iter().map(|&b| from_cp1252(b)).collect();
        self.event(format!("text {id} {text}"));
    }

    /// A key for the focused field; whether it handled it. Enter ends the edit and keeps the
    /// text, Escape ends it with the text the field had when it got the focus; both take the
    /// focus away and pass the key on to the field's layout.
    fn field_key(&mut self, i: usize, key: Key, shift: bool) -> bool {
        let edit_key = match key {
            Key::Left => EditKey::Left,
            Key::Right => EditKey::Right,
            Key::Home => EditKey::Home,
            Key::End => EditKey::End,
            Key::Delete => EditKey::Delete,
            Key::Backspace => EditKey::Backspace,
            Key::Enter | Key::Escape => {
                if key == Key::Escape
                    && let Kind::EditableText(f) = &self.tree.elements[i].kind
                {
                    let saved = f.saved.clone();
                    self.put_text(i, &saved);
                    self.field_changed(i);
                }
                self.set_focus(None);
                let parent = self.tree.elements[i].parent;
                let layout = parent.map_or(0, |p| self.tree.elements[p].id);
                self.event(format!("key {layout} {}", key.name()));
                self.actions.push(Action::Key(layout, key));
                // In a question the key answers it.
                if parent.is_some() && parent == self.modal {
                    self.dialog_key(key);
                }
                return true;
            }
            // The letters Y and N come as typed characters too: the field takes the character.
            Key::Y | Key::N => return true,
            _ => return false,
        };
        self.edit_field(i, |text, caret, limits| {
            edit(text, caret, edit_key, shift, limits)
        });
        true
    }

    /// A typed character (a Windows-1252 byte) for the focused field; whether it handled it.
    pub(crate) fn char(&mut self, byte: u8) -> bool {
        let Some(i) = self
            .focused()
            .filter(|&i| matches!(self.tree.elements[i].kind, Kind::EditableText(_)))
        else {
            return false;
        };
        self.edit_field(i, |text, caret, limits| {
            edit(text, caret, EditKey::Char(byte), false, limits)
        });
        true
    }

    /// Runs an edit on the text and caret of field `i`, and tells what came of it.
    fn edit_field(&mut self, i: usize, f: impl FnOnce(&mut Vec<u8>, &mut Caret, Limits) -> Edited) {
        let mut text = self.field_text(i);
        // The Enhanced profile takes the comma as a decimal mark too, whatever the host.
        let mark = if self.fixes { b',' } else { 0 };
        let Kind::EditableText(field) = &mut self.tree.elements[i].kind else {
            return;
        };
        let limits = Limits {
            numeric: field.numeric,
            limit: usize::try_from(field.char_limit).unwrap_or(0),
            mark,
        };
        let wide = field.wide;
        let mut caret = field.caret;
        let before = caret;
        let old = text.clone();
        let mut done = f(&mut text, &mut caret, limits);
        // A character that would make the text wider than the field is refused.
        if done == Edited::Changed && text.len() > old.len() && !wide && self.too_wide(i, &text) {
            done = Edited::Ignored;
        }
        match done {
            Edited::Changed => {
                let Kind::EditableText(field) = &mut self.tree.elements[i].kind else {
                    return;
                };
                field.caret = caret;
                self.tree.elements[i].text = Some(text);
                self.field_changed(i);
            }
            Edited::Moved if caret != before => {
                if let Kind::EditableText(field) = &mut self.tree.elements[i].kind {
                    field.caret = caret;
                }
                self.flag(i, DIRTY, true);
            }
            Edited::Ignored => {
                let id = self.id(i);
                self.event(format!("beep {id}"));
            }
            Edited::Moved => {}
        }
    }

    // ---- Keys and the wheel

    /// The element that has the keyboard focus.
    fn focused(&self) -> Option<usize> {
        (0..self.tree.elements.len()).find(|&i| self.tree.elements[i].state & FOCUSED != 0)
    }

    /// A key of the interface, `shift` meaning the Shift key is held: the focused text field or
    /// list box reads it. Whether it handled it.
    pub(crate) fn key(&mut self, key: Key, shift: bool) -> bool {
        let handled = match self.focused() {
            Some(i) => match self.tree.elements[i].kind {
                Kind::EditableText(_) => self.field_key(i, key, shift),
                Kind::ListBox(_) => self.list_key(i, key),
                _ => false,
            },
            None => false,
        };
        // An open question gets what the focused element leaves, and nothing goes further.
        if !handled && self.modal.is_some() {
            self.dialog_key(key);
            return true;
        }
        handled
    }

    /// The wheel turns by `notches` over element `i` (positive: away from the player): a list, a
    /// text or a scrolling region with a bar scrolls two rows per notch, up for a positive number,
    /// when it holds more than it shows (without a bar it does not scroll).
    pub(super) fn wheel(&mut self, i: usize, notches: i32) {
        // The wheel over a button of a scrolling region turns the region.
        let i = self.region_of(i).unwrap_or(i);
        let scrolls = match &self.tree.elements[i].kind {
            Kind::ListBox(_) | Kind::Text(_) | Kind::ScrollingRegion(_) => self.bar_of(i).is_some(),
            _ => false,
        };
        let Some((max_top, _)) = self.extent(i).filter(|_| scrolls) else {
            return;
        };
        if max_top == 0 {
            return;
        }
        let top = self.top_mut(i).map_or(0, |t| *t as i64);
        self.scroll_owner(i, top - WHEEL_ROWS * i64::from(notches));
    }

    // ---- Hover

    /// The pointer is at `at` over element `target` (or none): a bar highlights its part, a list
    /// its row.
    pub(super) fn widget_hover(&mut self, target: Option<usize>, at: (i32, i32)) {
        let Some(t) = target else { return };
        match self.tree.elements[t].kind {
            Kind::ScrollBar(_) => self.bar_hover(t, at),
            Kind::ListBox(_) => self.list_hover(t, at),
            _ => {}
        }
    }

    /// The pointer left element `i`.
    pub(super) fn widget_unhover(&mut self, i: usize) {
        let had = match &mut self.tree.elements[i].kind {
            Kind::ScrollBar(s) => s.bar.hover.take().is_some(),
            Kind::ListBox(l) => l.rows.hover.take().is_some(),
            _ => false,
        };
        if had {
            self.flag(i, DIRTY, true);
        }
    }
}

#[cfg(test)]
mod tests;
