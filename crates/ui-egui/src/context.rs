//! The right-click menu every view has (plans, ceiling plans, sections, elevations, the 3D view,
//! sheets and schedules), as Revit's: what the open view and the selection can do. A menu is groups
//! of [`Item`]s, drawn with separators between them; [`BimApp::context_items`] says which items the
//! moment offers, and [`BimApp::act`] does what one says. A new item is an [`Action`] variant, its
//! label (a row in `lang::WORDS`), the group it joins in `context_items`, and its arm in `act`.

use bimcraft_i18n::msg;

use egui::{Button, Response};

use crate::lang::{t, tf};
use crate::{BimApp, Sheet, Tool};

/// What an item of the menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// Esc: the tool's points, else the tool, else the selection.
    Cancel,
    /// Enter, with no tool running: the last tool again.
    Repeat,
    /// Recent Commands: the nth of the commands last used, newest first.
    Recent(u8),
    /// Select Previous: the selection before the last one, back.
    SelectPrevious,
    /// Create Similar (CS): the tool that makes the selected element's kind, with its type.
    CreateSimilar,
    /// Enter: a spline or a polyline made of the points clicked so far.
    Finish,
    /// Enter: the detail lines selected are a custom fill pattern's (Fill Patterns' New Pattern > Custom).
    FinishPick,
<<<<<<< HEAD
    /// Hide in View > Elements (EH), > Category (VH), > By Filter… (Visibility/Graphics' Filters tab).
    HideElements,
||||||| 445c3dcfb
    ZoomToFit,
    ZoomIn,
    ZoomOut,
    /// The 3D view's default orientation.
    HomeView,
    EditType,
    SelectAllInstances,
    HideElement,
=======
    ZoomToFit,
    ZoomIn,
    ZoomOut,
    /// The 3D view's default orientation.
    HomeView,
    /// The Family Editor on the family of what is selected.
    EditFamily,
    EditType,
    SelectAllInstances,
    HideElement,
>>>>>>> bim-par-upstream-moved-s1b
    HideCategory,
    HideByFilter,
    /// Override Graphics in View > By Element… (EO), > By Category…, > By Filter….
    OverrideElement,
    OverrideCategory,
    OverrideFilter,
    /// Unhide in View > Elements (EU), > Category (VU): in Reveal Hidden Elements mode, for what the view hides.
    UnhideElements,
    UnhideCategory,
    /// Edit Family: the selected component's family in the Family Editor.
    EditFamily,
    /// Select All Instances > Visible in View: what the view shows of the selected elements' types.
    SelectAllInstances,
    /// Select All Instances > In Entire Project: every element of the selected elements' types.
    SelectAllInstancesProject,
    CreateGroup,
    Ungroup,
    Delete,
    /// The linked CAD drawings selected, read again from their files.
    ReloadCad,
    /// The camera selected in a plan: open its 3D view.
    OpenView,
    /// Find Referring Views: the views showing this one's marker, in Go To View.
    FindReferringViews,
    /// Zoom In Region (ZR): a box dragged fills the view.
    ZoomInRegion,
    /// Zoom Out (2x) (ZO): half as close.
    ZoomOut,
    /// Zoom To Fit (ZF).
    ZoomToFit,
    /// Previous Pan/Zoom (ZP) and Next Pan/Zoom.
    PreviousZoom,
    NextZoom,
    /// Browsers > Project Browser, and Properties: the palettes shown or hidden.
    ProjectBrowser,
    Properties,
    /// Disallow Join and Allow Join, on a selected wall's or run's end: its joins refused, or taken up again.
    DisallowJoin,
    AllowJoin,
<<<<<<< HEAD
    /// The selected doors' and windows' From Room and To Room swapped (Revit's Flip From/To Room).
    FlipFromToRoom,
    /// Select Joined Elements: the walls joined to the walls selected, with them.
    SelectJoined,
    /// Select Panels and Select Mullions: the panels or mullions of the selected ones' curtain wall, as Revit's menu picks
    /// them (along a grid, on a grid line, inside, on the border, all of the host).
    SelectCurtain(crate::curtain::tools::Among),
    /// Snap Overrides: the nth of Revit's snap overrides ([`crate::SNAP_OVERRIDES`]), for the next point picked.
    SnapOverride(u8),
||||||| 445c3dcfb
=======
    /// The selected elements pinned where they are, or unpinned.
    Pin,
    Unpin,
    /// Edit Dimension References: the selected dimension's references picked again.
    EditDimensionReferences,
>>>>>>> bim-par-upstream-moved-s1b
}

impl Action {
    /// Its label, in English: the menu translates it.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Action::Cancel => "Cancel",
            Action::Repeat => msg!("Repeat Last Command"),
            Action::Recent(_) => "Recent",
            Action::SelectPrevious => msg!("Select Previous"),
            Action::CreateSimilar => msg!("Create Similar"),
            Action::Finish => msg!("Finish Drawing"),
            Action::FinishPick => "Finish",
<<<<<<< HEAD
            Action::HideElements | Action::UnhideElements => msg!("Elements"),
            Action::HideCategory | Action::UnhideCategory => "Category",
            Action::HideByFilter | Action::OverrideFilter => msg!("By Filter…"),
            Action::OverrideElement => msg!("By Element…"),
            Action::OverrideCategory => msg!("By Category…"),
            Action::EditFamily => "Edit Family",
            Action::SelectAllInstances => msg!("Visible in View"),
            Action::SelectAllInstancesProject => msg!("In Entire Project"),
||||||| 445c3dcfb
            Action::ZoomToFit => "Zoom to Fit",
            Action::ZoomIn => "Zoom In",
            Action::ZoomOut => "Zoom Out",
            Action::HomeView => "Home View",
            Action::EditType => "Edit Type",
            Action::SelectAllInstances => msg!("Select All Instances"),
            Action::HideElement => "Hide Element",
            Action::HideCategory => "Hide Category",
            Action::OverrideGraphics => "Override Graphics",
=======
            Action::ZoomToFit => "Zoom to Fit",
            Action::ZoomIn => "Zoom In",
            Action::ZoomOut => "Zoom Out",
            Action::HomeView => "Home View",
            Action::EditFamily => "Edit Family",
            Action::EditType => "Edit Type",
            Action::SelectAllInstances => msg!("Select All Instances"),
            Action::HideElement => "Hide Element",
            Action::HideCategory => "Hide Category",
            Action::OverrideGraphics => "Override Graphics",
>>>>>>> bim-par-upstream-moved-s1b
            Action::CreateGroup => msg!("Create Group"),
            Action::Ungroup => msg!("Ungroup"),
            Action::Delete => "Delete",
            Action::ReloadCad => msg!("Reload CAD"),
            Action::OpenView => msg!("Open Camera View"),
            Action::FindReferringViews => msg!("Find Referring Views"),
            Action::ZoomInRegion => msg!("Zoom In Region"),
            Action::ZoomOut => msg!("Zoom Out (2x)"),
            Action::ZoomToFit => msg!("Zoom To Fit"),
            Action::PreviousZoom => msg!("Previous Pan/Zoom"),
            Action::NextZoom => msg!("Next Pan/Zoom"),
            Action::ProjectBrowser => "Project Browser",
            Action::Properties => "Properties",
            Action::DisallowJoin => msg!("Disallow Join"),
            Action::AllowJoin => msg!("Allow Join"),
<<<<<<< HEAD
            Action::FlipFromToRoom => msg!("Flip From/To Room"),
            Action::SnapOverride(_) => "Snap Override",
            Action::SelectJoined => msg!("Select Joined Elements"),
            Action::SelectCurtain(among) => among.label(),
||||||| 445c3dcfb
=======
            Action::Pin => msg!("Pin"),
            Action::Unpin => msg!("Unpin"),
            Action::EditDimensionReferences => msg!("Edit Dimension References"),
>>>>>>> bim-par-upstream-moved-s1b
        }
    }

    /// The submenu it belongs to, as Revit's menu holds Hide in View, Override Graphics in View, Unhide in View, Select All
    /// Instances, Recent Commands and Browsers.
    pub(crate) fn parent(self) -> Option<&'static str> {
        match self {
<<<<<<< HEAD
            Action::HideElements | Action::HideCategory | Action::HideByFilter => Some(msg!("Hide in View")),
            Action::OverrideElement | Action::OverrideCategory | Action::OverrideFilter => Some(msg!("Override Graphics in View")),
            Action::UnhideElements | Action::UnhideCategory => Some(msg!("Unhide in View")),
            Action::SelectAllInstances | Action::SelectAllInstancesProject => Some(msg!("Select All Instances")),
            Action::Recent(_) => Some(msg!("Recent Commands")),
            Action::ProjectBrowser => Some(msg!("Browsers")),
            Action::SnapOverride(_) => Some(msg!("Snap Overrides")),
            Action::SelectCurtain(among) => Some(if among.mullions() { msg!("Select Mullions") } else { msg!("Select Panels") }),
||||||| 445c3dcfb
            Action::Cancel => Some("Esc"),
            Action::Finish | Action::FinishPick => Some("Enter"),
            Action::ZoomToFit => Some("ZF"),
            Action::SelectAllInstances => Some("SA"),
            Action::HideElement => Some("EH"),
            Action::HideCategory => Some("VH"),
            Action::CreateGroup => Some("GP"),
            Action::Ungroup => Some("UG"),
            Action::Delete => Some("Del"),
=======
            Action::Cancel => Some("Esc"),
            Action::Finish | Action::FinishPick => Some("Enter"),
            Action::ZoomToFit => Some("ZF"),
            Action::SelectAllInstances => Some("SA"),
            Action::HideElement => Some("EH"),
            Action::HideCategory => Some("VH"),
            Action::CreateGroup => Some("GP"),
            Action::Ungroup => Some("UG"),
            Action::Delete => Some("Del"),
            Action::Pin => Some("PN"),
            Action::Unpin => Some("UP"),
>>>>>>> bim-par-upstream-moved-s1b
            _ => None,
        }
    }
}

/// An item of the menu: what it does, and whether it can now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub action: Action,
    pub enabled: bool,
    /// What Repeat repeats, in English: its label says "Repeat [Wall]".
    pub of: Option<&'static str>,
    /// A palette's item is ticked while it shows (Project Browser, Properties).
    pub checked: Option<bool>,
}

impl Item {
    pub(crate) fn new(action: Action, enabled: bool) -> Item {
        Item { action, enabled, of: None, checked: None }
    }

    /// The item as its menu words it.
    fn label(&self) -> String {
        match self.of {
            Some(of) if self.action == Action::Repeat => tf(msg!("Repeat [{}]"), &[t(of)]),
            Some(of) if matches!(self.action, Action::Recent(_) | Action::SnapOverride(_)) => t(of).to_string(),
            _ => t(self.action.label()).to_string(),
        }
    }
}

/// The menu of `groups` on `response`'s right click; the item clicked goes to `chosen`. Free of the
/// app, so a view drawing in a closure that holds it can still offer the menu.
pub(crate) fn menu(response: &Response, groups: &[Vec<Item>], chosen: &mut Option<Action>) {
    response.context_menu(|ui| {
        for (i, group) in groups.iter().filter(|g| !g.is_empty()).enumerate() {
            if i > 0 {
                ui.separator();
            }
            let mut at = 0;
            while at < group.len() {
                let Some(parent) = group[at].action.parent() else {
                    item_button(ui, &group[at], chosen);
                    at += 1;
                    continue;
                };
                // Items of one parent are its submenu, as Revit's Hide in View and Recent Commands are.
                let end = group[at..].iter().position(|x| x.action.parent() != Some(parent)).map_or(group.len(), |n| at + n);
                let subs = &group[at..end];
                let any = subs.iter().any(|x| x.enabled);
                ui.add_enabled_ui(any, |ui| {
                    // egui marks a submenu with "⏵", which the page's fonts (Plex, without egui's symbol face) draw as a box:
                    // Plex's own "›" stands in for it.
                    egui::containers::menu::SubMenuButton::from_button(Button::new(t(parent)).right_text(SUBMENU_ARROW)).ui(ui, |ui| {
                        for sub in subs {
                            item_button(ui, sub, chosen);
                        }
                    });
                });
                at = end;
            }
        }
    });
}

/// What marks an item that opens a submenu: a glyph the interface's own font has.
pub(crate) const SUBMENU_ARROW: &str = "›";

/// One item as a button of the open menu; a click puts its action in `chosen` and closes the menu. Revit's menu shows no
/// keys beside its items; a palette's is ticked while it shows.
fn item_button(ui: &mut egui::Ui, item: &Item, chosen: &mut Option<Action>) {
    let button = Button::new(item.label()).selected(item.checked == Some(true));
    if ui.add_enabled(item.enabled, button).clicked() {
        *chosen = Some(item.action);
        ui.close_kind(egui::UiKind::Menu);
        ui.close();
    }
}

/// Go To View, as Find Referring Views opens it: the views that show the active one's marker, one to open.
pub(crate) struct GoToView {
    pub(crate) views: Vec<(Sheet, String)>,
    pub(crate) picked: usize,
}

impl BimApp {
    /// What the menu offers now, in groups, in Revit's order: cancelling and repeating; a wall's joins, on its end; what the
    /// selection does in the view; selecting and deleting; the view's own (referring views, zooming; not in a schedule);
    /// the palettes.
    pub(crate) fn context_items(&self) -> Vec<Vec<Item>> {
        let some = !self.selection.is_empty();
        // Revit's order: Cancel, then Repeat [last command] and Recent Commands (the five last used, newest first) while
        // no tool runs, then Select Previous.
        let mut first = vec![Item::new(Action::Cancel, some || self.tool != Tool::Modify)];
        if self.tool == Tool::Modify && self.flow.pending.is_none() {
            if let Some(last) = self.flow.last.as_ref() {
                first.push(Item { of: Some(crate::selecting::tool_name(last)), ..Item::new(Action::Repeat, true) });
            }
            let recent = self.flow.recent.iter().take(crate::selecting::RECENT).enumerate();
            first.extend(
                recent.map(|(i, tool)| Item { of: Some(crate::selecting::tool_name(tool)), ..Item::new(Action::Recent(i as u8), true) }),
            );
        }
        first.push(Item::new(Action::SelectPrevious, !self.previous_selection().is_empty()));
        if self.finishable() {
            first.insert(0, Item::new(Action::Finish, true));
        }
        if self.picking_pattern_lines() {
            first.insert(0, Item::new(Action::FinishPick, true));
        }
        let mut groups = vec![first];
        // Snap Overrides, while a tool picks points, as Revit's menu has them.
        if self.tool != Tool::Modify {
            let overrides = crate::SNAP_OVERRIDES.iter().enumerate();
            groups.push(
                overrides.map(|(i, (_, name, _))| Item { of: Some(name), ..Item::new(Action::SnapOverride(i as u8), true) }).collect(),
            );
        }
        if some {
            let m = &self.session.model;
            // Revit offers Disallow Join or Allow Join on a selected wall's end, where the join is: in a plan, on its end grip;
            // in a section or the 3D view, which draw no end grips yet, on the walls and runs selected. A schedule has none.
            let join_of = |id: &bimcraft_core::model::Id| match m.elements.get(*id) {
                Some(bimcraft_core::model::Element::Wall(w)) => Some(w.join),
                Some(e) => e.run().map(|r| r.join),
                None => None,
            };
            let joins: Vec<bool> = match self.sheet {
                // The end under the pointer: a wall's own end (Allow Join is each end's), a run's whole.
                Sheet::Plan(_) | Sheet::Ceiling(_) => self
                    .menu_end
                    .filter(|(sheet, id, _)| *sheet == self.sheet && self.selection.contains(id))
                    .and_then(|(_, id, end)| m.wall(id).map(|w| w.joins(end)).or_else(|| join_of(&id)))
                    .into_iter()
                    .collect(),
                Sheet::Section(_) | Sheet::View3D => self.selection.iter().filter_map(join_of).collect(),
                Sheet::Paper(_) | Sheet::Schedule(_) | Sheet::Table(_) => Vec::new(),
            };
            let mut join = Vec::new();
            if joins.iter().any(|j| *j) {
                join.push(Item::new(Action::DisallowJoin, true));
            }
            if joins.iter().any(|j| !*j) {
                join.push(Item::new(Action::AllowJoin, true));
            }
            if !join.is_empty() {
                groups.push(join);
            }
            // A camera picked in a plan: open its 3D view, or delete it.
            let camera =
                matches!(self.selection.as_slice(), [id] if matches!(m.elements.get(id), Some(bimcraft_core::model::Element::View3D(_))));
            if camera {
                groups.push(vec![Item::new(Action::OpenView, true)]);
            } else {
<<<<<<< HEAD
                let mut view = Vec::new();
                // What the view on screen hides and paints; in Reveal Hidden Elements mode, what it hides comes back, and
                // what of the selection it shows can still be hidden.
                if self.graphic_view().is_some() {
                    let (elements, categories) = if self.revealing() { self.hidden_selection() } else { Default::default() };
                    let hidden = !elements.is_empty() || !categories.is_empty();
                    if !hidden || self.selection_partly_shown() {
                        view.extend([
                            Item::new(Action::HideElements, true),
                            Item::new(Action::HideCategory, true),
                            Item::new(Action::HideByFilter, true),
                        ]);
                    }
                    if hidden {
                        view.extend([
                            Item::new(Action::UnhideElements, !elements.is_empty()),
                            Item::new(Action::UnhideCategory, !categories.is_empty()),
                        ]);
                    }
                    view.extend([
                        Item::new(Action::OverrideElement, true),
                        Item::new(Action::OverrideCategory, true),
                        Item::new(Action::OverrideFilter, true),
                    ]);
                }
                view.push(Item::new(Action::CreateSimilar, self.selection.len() == 1));
                // A loadable family's: system families (walls, floors) have no family to edit.
                if self.family_in_hand().is_some() {
                    view.push(Item::new(Action::EditFamily, true));
                }
                groups.push(view);
||||||| 445c3dcfb
                groups.push(vec![
                    Item::new(Action::EditType, self.type_subject().is_some()),
                    Item::new(Action::SelectAllInstances, true),
                    Item::new(Action::Delete, true),
                ]);
=======
                // A family instance selected: its family, as Revit offers it.
                let family = self.selection.iter().any(|id| m.elements.get(id).is_some_and(|e| e.family().is_some()));
                let mut edits = Vec::new();
                if family {
                    edits.push(Item::new(Action::EditFamily, true));
                }
                edits.extend([
                    Item::new(Action::EditType, self.type_subject().is_some()),
                    Item::new(Action::SelectAllInstances, true),
                    Item::new(Action::Delete, true),
                ]);
                groups.push(edits);
                // What is pinned stays where it is until it is unpinned.
                let pinned: Vec<bool> = self.selection.iter().map(|id| m.is_pinned(*id)).collect();
                groups.push(vec![Item::new(Action::Pin, pinned.iter().any(|p| !*p)), Item::new(Action::Unpin, pinned.iter().any(|p| *p))]);
>>>>>>> bim-par-upstream-moved-s1b
                // Detail lines, regions and notes group; a group comes apart.
                let groupable = self.selection.iter().all(|id| m.elements.get(*id).is_some_and(bimcraft_core::groups::holds));
                if groupable || self.group_selected() {
                    groups.push(vec![Item::new(Action::CreateGroup, groupable), Item::new(Action::Ungroup, self.group_selected())]);
                }
            }
            if !self.linked_cads().is_empty() {
                groups.push(vec![Item::new(Action::ReloadCad, true)]);
            }
            // Doors and windows: their From Room and To Room swapped, as Revit's.
            if self.selection.iter().any(|id| {
                matches!(m.elements.get(*id), Some(bimcraft_core::model::Element::Door(_) | bimcraft_core::model::Element::Window(_)))
            }) {
                groups.push(vec![Item::new(Action::FlipFromToRoom, true)]);
            }
            let mut select = if camera {
                Vec::new()
            } else {
                vec![Item::new(Action::SelectAllInstances, true), Item::new(Action::SelectAllInstancesProject, true)]
            };
            // A wall's: the walls joined to it, to drag the join as one.
            if self.selection.iter().any(|id| m.wall(*id).is_some()) {
                select.insert(0, Item::new(Action::SelectJoined, true));
            }
<<<<<<< HEAD
            // A curtain wall's, a panel's and a mullion's: Select Panels and Select Mullions.
            select.extend(self.curtain_select_items());
            select.push(Item::new(Action::Delete, true));
            groups.push(select);
||||||| 445c3dcfb
=======
            // A dimension selected alone may have its references edited.
            if let [id] = self.selection.as_slice()
                && let Some(bimcraft_core::model::Element::Dimension(d)) = m.elements.get(*id)
                && !d.alignment
            {
                groups.push(vec![Item::new(Action::EditDimensionReferences, true)]);
            }
>>>>>>> bim-par-upstream-moved-s1b
        }
<<<<<<< HEAD
        let flat = matches!(self.sheet, Sheet::Plan(_) | Sheet::Ceiling(_) | Sheet::Section(_) | Sheet::Paper(_));
        if !matches!(self.sheet, Sheet::Schedule(_) | Sheet::Table(_)) {
            groups.push(vec![Item::new(Action::FindReferringViews, !self.referring_views().is_empty())]);
            let (back, ahead) = self.pan_zoom_steps();
            groups.push(vec![
                Item::new(Action::ZoomInRegion, flat),
                Item::new(Action::ZoomOut, true),
                Item::new(Action::ZoomToFit, true),
                Item::new(Action::PreviousZoom, back),
                Item::new(Action::NextZoom, ahead),
            ]);
||||||| 445c3dcfb
        let zoom = vec![Item::new(Action::ZoomToFit, true), Item::new(Action::ZoomIn, true), Item::new(Action::ZoomOut, true)];
        match self.sheet {
            Sheet::Plan(_) | Sheet::Ceiling(_) | Sheet::Section(_) | Sheet::Paper(_) => groups.push(zoom),
            Sheet::View3D => {
                groups.push(vec![Item::new(Action::WorkPlane, self.sketch.is_none())]);
                groups.push([vec![Item::new(Action::HomeView, true)], zoom].concat());
            }
            Sheet::Schedule(_) | Sheet::Table(_) => {}
=======
        let zoom = vec![Item::new(Action::ZoomToFit, true), Item::new(Action::ZoomIn, true), Item::new(Action::ZoomOut, true)];
        match self.sheet {
            Sheet::Plan(_) | Sheet::Ceiling(_) | Sheet::Section(_) | Sheet::Paper(_) => groups.push(zoom),
            Sheet::View3D => {
                groups.push(vec![Item::new(Action::WorkPlane, self.sketch.is_none())]);
                groups.push([vec![Item::new(Action::HomeView, true)], zoom].concat());
            }
            Sheet::Schedule(_) | Sheet::Table(_) | Sheet::Family(..) => {}
>>>>>>> bim-par-upstream-moved-s1b
        }
        groups.push(vec![
            Item { checked: Some(self.docking.shown(crate::dock::Palette::Browser)), ..Item::new(Action::ProjectBrowser, true) },
            Item { checked: Some(self.docking.shown(crate::dock::Palette::Properties)), ..Item::new(Action::Properties, true) },
        ]);
        groups
    }

    /// Do what `action` says.
    pub(crate) fn act(&mut self, action: Action) {
        match action {
            Action::Cancel => self.escape(),
            Action::Repeat => {
                self.repeat_last();
            }
            Action::Recent(i) => self.repeat_recent(usize::from(i)),
            Action::SelectPrevious => self.select_previous(),
            Action::SelectJoined => self.select_joined(),
            Action::SelectCurtain(among) => self.select_among(among),
            Action::SnapOverride(i) => self.snap_once = crate::SNAP_OVERRIDES.get(usize::from(i)).and_then(|(.., once)| *once),
            Action::CreateSimilar => self.create_similar(),
            Action::Finish => self.finish_open_shape(),
            Action::FinishPick => self.finish_pattern_lines(),
<<<<<<< HEAD
            Action::HideElements => self.hide_selection(false),
||||||| 445c3dcfb
            Action::ZoomToFit => self.fit(),
            Action::ZoomIn => self.zoom_view(1.25),
            Action::ZoomOut => self.zoom_view(0.8),
            Action::HomeView => self.home3d(),
            Action::EditType => self.edit_type(),
            Action::SelectAllInstances => self.select_all_instances(),
            Action::HideElement => self.hide_selection(false),
=======
            Action::ZoomToFit => self.fit(),
            Action::ZoomIn => self.zoom_view(1.25),
            Action::ZoomOut => self.zoom_view(0.8),
            Action::HomeView => self.home3d(),
            Action::EditFamily => {
                if let Some(f) = self.family_in_hand() {
                    self.edit_family(&f);
                }
            }
            Action::EditType => self.edit_type(),
            Action::SelectAllInstances => self.select_all_instances(),
            Action::HideElement => self.hide_selection(false),
>>>>>>> bim-par-upstream-moved-s1b
            Action::HideCategory => self.hide_selection(true),
            Action::HideByFilter | Action::OverrideFilter => self.open_graphics(crate::graphics::FILTERS_TAB),
            Action::OverrideElement => self.override_selection(),
            Action::OverrideCategory => self.override_selection_category(),
            Action::UnhideElements => self.unhide_selection(false),
            Action::UnhideCategory => self.unhide_selection(true),
            Action::EditFamily => {
                if let Some(f) = self.family_in_hand() {
                    self.edit_family(&f);
                }
            }
            Action::SelectAllInstances => self.select_all_instances(),
            Action::SelectAllInstancesProject => self.select_all_instances_in_project(),
            Action::CreateGroup => self.create_group(),
            Action::Ungroup => self.ungroup(),
            Action::Delete => self.delete(),
            Action::ReloadCad => {
                for cad in self.linked_cads() {
                    self.run("reload_cad", serde_json::json!({"cad": cad}));
                }
            }
            Action::OpenView => {
                if let Some(&id) = self.selection.first() {
                    self.open_3d(Some(id));
                }
            }
            Action::FindReferringViews => {
                let views = self.referring_views();
                if !views.is_empty() {
                    self.go_to_view = Some(GoToView { views, picked: 0 });
                }
            }
            Action::ZoomInRegion => self.zoom_region(),
            Action::ZoomOut => self.zoom_view(0.5),
            Action::ZoomToFit => self.fit(),
            Action::PreviousZoom => self.previous_zoom(),
            Action::NextZoom => self.next_zoom(),
            Action::ProjectBrowser => self.toggle_browser(),
            Action::Properties => self.toggle_properties(),
            Action::DisallowJoin => self.set_joins(false),
            Action::AllowJoin => self.set_joins(true),
<<<<<<< HEAD
            Action::FlipFromToRoom => self.flip_from_to_room(),
        }
    }

    /// Swap the From Room and To Room of every selected door and window, as one command.
    fn flip_from_to_room(&mut self) {
        let m = &self.session.model;
        let ids: Vec<bimcraft_core::model::Id> = self
            .selection
            .iter()
            .copied()
            .filter(|id| {
                matches!(m.elements.get(*id), Some(bimcraft_core::model::Element::Door(_) | bimcraft_core::model::Element::Window(_)))
            })
            .collect();
        if !ids.is_empty() {
            self.run("flip_from_to_room", serde_json::json!({"ids": ids}));
        }
    }

    /// The selection before the last one, as Select Previous brings it back: what of it is still there.
    pub(crate) fn previous_selection(&self) -> Vec<bimcraft_core::model::Id> {
        let m = &self.session.model;
        self.selection_before.iter().copied().filter(|id| m.elements.get(*id).is_some()).collect()
    }

    /// Keep the selection a change replaces, for Select Previous. Once a frame.
    pub(crate) fn note_selection(&mut self) {
        if self.selection != self.selection_seen {
            // The end a right click landed on is the old selection's.
            self.menu_end = None;
            let seen = std::mem::replace(&mut self.selection_seen, self.selection.clone());
            if !seen.is_empty() {
                self.selection_before = seen;
            }
        }
    }

    /// Select Previous: the selection before this one, again.
    /// Select Joined Elements, as Revit's: the walls that end where a selected wall ends, the wall it ends on and those
    /// that end on it, added to the selection.
    fn select_joined(&mut self) {
        use bimcraft_core::walls;
        let m = &self.session.model;
        let mut all: std::collections::BTreeSet<bimcraft_core::model::Id> = self.selection.iter().copied().collect();
        for id in self.selection.iter().copied().filter(|id| m.wall(*id).is_some()) {
            all.extend([false, true].into_iter().flat_map(|end| walls::joined_at(m, id, end)));
            all.extend(walls::ending_on(m, id).into_iter().map(|(other, _)| other));
        }
        // What was selected stays first, in its order.
        let mut selection = self.selection.clone();
        selection.extend(all.into_iter().filter(|id| !self.selection.contains(id)));
        self.selection = selection;
        self.raise_context();
    }

    fn select_previous(&mut self) {
        let before = self.previous_selection();
        if !before.is_empty() {
            self.selection = before;
            self.raise_context();
        }
    }

    /// Whether the view on screen has a pan or zoom to go back to, and one to go forward to again.
    fn pan_zoom_steps(&self) -> (bool, bool) {
        match self.sheet {
            Sheet::Plan(id) | Sheet::Ceiling(id) | Sheet::Section(id) | Sheet::Paper(id) => self.canvas.steps(id),
            _ => (false, false),
        }
    }

    /// The views that show the active view's marker, as Find Referring Views lists them: the floor and ceiling plans a
    /// section's or an elevation's line shows on, the plan a camera stands on.
    pub(crate) fn referring_views(&self) -> Vec<(Sheet, String)> {
        use bimcraft_core::model::Element;
        let m = &self.session.model;
        let id = match self.sheet {
            Sheet::Section(id) => id,
            Sheet::View3D => match self.active_3d() {
                Some(id) => id,
                None => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        let mut plans: Vec<bimcraft_core::model::Id> = Vec::new();
        for (level, e) in m.elements.iter() {
            if matches!(e, Element::Level(_)) {
                plans.push(*level);
                plans.extend(m.plan_views(*level).into_iter().map(|(v, _)| v));
            }
        }
        let shows = |plan: bimcraft_core::model::Id| match m.elements.get(id) {
            Some(Element::Section(_) | Element::Elevation(_)) => bimcraft_core::graphics::Look::of(m, plan).shows(id),
            Some(Element::View3D(v)) => {
                let level = m.plan_view(plan).map_or(Some(plan), |p| m.elements.id(p.level));
                v.camera.is_some_and(|c| level.is_some() && m.camera_level(c.eye[2]) == level)
            }
            _ => false,
        };
        let plans: Vec<bimcraft_core::model::Id> = plans.into_iter().filter(|p| shows(*p)).collect();
        // A section's or an elevation's line is drawn in ceiling plans too, which have their floor plans' graphics.
        let ceilings = matches!(m.elements.get(id), Some(Element::Section(_) | Element::Elevation(_)));
        let sheets = plans.iter().map(|p| Sheet::Plan(*p)).chain(plans.iter().filter(|_| ceilings).map(|p| Sheet::Ceiling(*p)));
        sheets.map(|s| (s, self.view_title(s))).collect()
    }

    /// Go To View, while it's open: the referring views, one picked, opened with Open View.
    pub(crate) fn go_to_view_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.go_to_view.take() else { return };
        let (mut open, mut close) = (false, false);
        let r = crate::popup::Modal::new(egui::Id::new("go-to-view"), t("Go To View")).width(380.0).show(ctx, |ui| {
            crate::popup::body(ui, |ui| {
                for (i, (_, name)) in d.views.iter().enumerate() {
                    let r = ui.selectable_label(d.picked == i, name);
                    if r.clicked() {
                        d.picked = i;
                    }
                    if r.double_clicked() {
                        open = true;
                    }
                }
            });
            crate::popup::footer(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    close = ui.button(t("Cancel")).clicked();
                    open |= ui.button(t("Open View")).clicked();
                });
            });
        });
        if open && let Some((sheet, _)) = d.views.get(d.picked) {
            self.open_sheet(*sheet);
        } else if !close && !r.should_close() {
            self.go_to_view = Some(d);
||||||| 445c3dcfb
=======
            Action::Pin => self.set_pinned(true),
            Action::Unpin => self.set_pinned(false),
            Action::EditDimensionReferences => self.start_dimension_refs_edit(),
        }
    }

    /// Pin every selected element, or unpin them, as one command; those already as asked are left.
    pub(crate) fn set_pinned(&mut self, pinned: bool) {
        let ids: Vec<bimcraft_core::model::Id> =
            self.selection.iter().copied().filter(|id| self.session.model.is_pinned(*id) != pinned).collect();
        if !ids.is_empty() {
            self.run(if pinned { "pin" } else { "unpin" }, serde_json::json!({"ids": ids}));
>>>>>>> bim-par-upstream-moved-s1b
        }
    }

    /// Turn the joins of every selected wall and run off or on, as one command: the flag acts on the
    /// whole element, both ends alike, and is saved with it.
    fn set_joins(&mut self, join: bool) {
        // On a wall's end grip in a plan: that end's own, as Revit's. (Allowing takes up the whole wall's too, should it
        // have been refused altogether.)
        if let Some((_, id, end)) = self.menu_end.filter(|(sheet, id, _)| *sheet == self.sheet && self.session.model.wall(*id).is_some()) {
            let key = if end { "join_end" } else { "join_start" };
            let mut p = serde_json::json!({"id": id, key: join});
            if join {
                p["join"] = serde_json::json!(true);
            }
            self.run("modify", p);
            return;
        }
        let ids: Vec<bimcraft_core::model::Id> = self
            .selection
            .iter()
            .copied()
            .filter(|id| {
                self.session
                    .model
                    .elements
                    .get(*id)
                    .is_some_and(|e| matches!(e, bimcraft_core::model::Element::Wall(_)) || e.run().is_some())
            })
            .collect();
        if !ids.is_empty() {
            self.run("modify", serde_json::json!({"ids": ids, "join": join}));
        }
    }

    /// The linked CAD drawings the selection places, when all it holds are imports of linked drawings; else none.
    fn linked_cads(&self) -> Vec<String> {
        let m = &self.session.model;
        let mut names = Vec::new();
        for id in &self.selection {
            match m.elements.get(*id) {
                Some(bimcraft_core::model::Element::CadImport(ci)) if m.cads.get(&ci.cad).is_some_and(|c| c.path().is_some()) => {
                    if !names.contains(&ci.cad) {
                        names.push(ci.cad.clone());
                    }
                }
                _ => return Vec::new(),
            }
        }
        names
    }

    /// The menu on a view's `response`, doing what's chosen from it. A right click on a selected wall's or run's end grip
    /// offers its join.
    pub(crate) fn context_menu(&mut self, response: &Response) {
        if response.secondary_clicked() {
            self.menu_end = response.interact_pointer_pos().and_then(|at| self.end_under(at)).map(|(id, end)| (self.sheet, id, end));
        }
        let groups = self.context_items();
        let mut chosen = None;
        menu(response, &groups, &mut chosen);
        if let Some(action) = chosen {
            self.act(action);
        }
    }
}
