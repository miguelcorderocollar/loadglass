//! Opening forms and pickers, requesting and running manage actions, and
//! closing overlays.

use super::*;

impl InventoryApp {
    pub(super) fn copy_path(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected_record().map(|r| r.path.clone()) else {
            return self.show_toast(t("action.nothingToCopy"), Tone::Bad, cx);
        };
        if path.is_empty() {
            return self.show_toast(t("action.noPath"), Tone::Bad, cx);
        }
        cx.write_to_clipboard(ClipboardItem::new_string(path));
        self.show_toast(t("action.copiedPath"), Tone::Good, cx);
    }

    pub(super) fn copy_text(&mut self, text: String, done: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_toast(done, Tone::Good, cx);
    }

    /// Opens the record's folder (`file == false`) or file with the system
    /// handler (xdg-open, open, explorer). Runs off the UI thread.
    pub(super) fn open_path(&mut self, file: bool, cx: &mut Context<Self>) {
        let Some(path) = self.selected_record().map(|r| r.path.clone()) else {
            return;
        };
        if path.is_empty() {
            return self.show_toast(t("action.noPath"), Tone::Bad, cx);
        }
        let path = PathBuf::from(path);
        if !path.exists() {
            return self.show_toast(t("action.pathMissing"), Tone::Bad, cx);
        }
        let target = if file || path.is_dir() {
            path
        } else {
            path.parent().map(Path::to_path_buf).unwrap_or(path)
        };
        let done = if file && target.is_file() {
            t("desktop.openedFile")
        } else {
            t("action.openedFolder")
        };
        let task = cx
            .background_executor()
            .spawn(async move { open_with_system(&target) });
        cx.spawn(async move |this, cx| {
            let ok = task.await;
            let _ = this.update(cx, |this, cx| {
                if ok {
                    this.show_toast(done, Tone::Good, cx);
                } else {
                    this.show_toast(t("action.openFailed"), Tone::Bad, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn open(&mut self, open: Open, cx: &mut Context<Self>) {
        match open {
            Open::Settings => self.open_settings(),
            Open::Install => self.open_form(FormKind::InstallSkill, cx),
            Open::AddMcp => self.open_form(FormKind::AddMcp, cx),
            Open::Update => self.request_manage(ManageAction::Update, cx),
            Open::Remove => self.open_remove(cx),
            Open::Toggle => self.request_plugin_toggle(cx),
            Open::Link => self.open_picker(PickerAction::Link, cx),
            Open::Unlink => self.open_picker(PickerAction::Unlink, cx),
            Open::Check => self.start_manage(manage::check_request(), cx),
            Open::UpdateAll => self.start_manage(manage::update_all_request(), cx),
            Open::Read => {
                if let Some(id) = self
                    .selected_record()
                    .filter(|r| r.kind == Kind::Skill)
                    .map(|r| r.id.clone())
                {
                    self.open_reader(&id, None, cx);
                }
            }
            Open::Switch(client) => {
                let request = match (self.selected_record(), self.snapshot.as_deref()) {
                    (Some(r), Some(snapshot)) => manage::toggle_request(r, snapshot, &client),
                    _ => None,
                };
                match request {
                    Some(request) => self.start_manage(request, cx),
                    None => self.show_toast(t("desktop.cannotManage"), Tone::Bad, cx),
                }
            }
        }
        cx.notify();
    }

    pub(super) fn open_form(&mut self, kind: FormKind, cx: &mut Context<Self>) {
        let supported = match kind {
            FormKind::InstallSkill => manage::Tool::Skills,
            FormKind::AddMcp => manage::Tool::AddMcp,
        };
        let clients = manage::client_choices(self.snapshot.as_deref(), supported);
        let colors = input_colors(&self.theme);
        let placeholders: Vec<String> = match kind {
            FormKind::InstallSkill => vec![t("add.skillPlaceholder")],
            FormKind::AddMcp => vec![t("add.mcpPlaceholder"), t("add.namePlaceholder")],
        };
        let prefill = self.prefill.take();
        let inputs: Vec<Entity<TextInput>> = placeholders
            .into_iter()
            .enumerate()
            .map(|(i, placeholder)| {
                let value = if i == 0 { prefill.clone() } else { None };
                cx.new(|cx| {
                    let mut input = TextInput::new(placeholder, colors, cx);
                    if let Some(value) = value {
                        input.set_text(&value, cx);
                    }
                    input
                })
            })
            .collect();
        self.overlay = Overlay::Form(Form {
            kind,
            inputs,
            clients: clients.into_iter().map(|c| (c, true)).collect(),
            focus: 0,
            error: None,
            focus_pending: true,
        });
    }

    pub(super) fn open_picker(&mut self, action: PickerAction, cx: &mut Context<Self>) {
        let (Some(r), Some(snapshot)) = (self.selected_record().cloned(), self.snapshot.clone())
        else {
            return;
        };
        let options = match action {
            PickerAction::Link => manage::link_targets(&r, &snapshot),
            PickerAction::Unlink => manage::unlink_sources(&r, &snapshot),
        };
        if options.is_empty() {
            let key = match action {
                PickerAction::Link => "desktop.noLinkTargets",
                PickerAction::Unlink => "desktop.noUnlink",
            };
            return self.show_toast(t(key), Tone::Bad, cx);
        }
        if options.len() == 1 {
            return self.pick(action, &r.id, &options[0], cx);
        }
        self.overlay = Overlay::Picker(Picker {
            action,
            record_id: r.id.clone(),
            name: r.name.clone(),
            options,
            selected: 0,
        });
    }

    pub(super) fn pick(
        &mut self,
        action: PickerAction,
        record_id: &str,
        client: &str,
        cx: &mut Context<Self>,
    ) {
        let (Some(inv), Some(snapshot)) = (&self.inventory, &self.snapshot) else {
            return;
        };
        let Some(record) = inv.records.iter().find(|r| r.id == record_id) else {
            return;
        };
        let request = match action {
            PickerAction::Link => manage::link_request(record, snapshot, client),
            PickerAction::Unlink => manage::unlink_request(record, snapshot, client),
        };
        if let Some(request) = request {
            self.start_manage(request, cx);
        }
    }

    /// "Keep this one" on a Location row (`location_id`), or `S` for the
    /// selected record's own copy: `manage dedupe`, dry run first.
    pub(super) fn keep_copy(&mut self, location_id: Option<&str>, cx: &mut Context<Self>) {
        let (Some(r), Some(snapshot)) = (self.selected_record().cloned(), self.snapshot.clone())
        else {
            return;
        };
        let request = match location_id {
            Some(id) => r
                .locations
                .iter()
                .find(|l| l.id == id)
                .and_then(|l| crate::dedupe::keep_request(&r, l, &snapshot)),
            None => crate::dedupe::keep_selected(&r, &snapshot),
        };
        match request {
            Some(request) => self.start_manage(request, cx),
            None => self.show_toast(t("desktop.cannotKeep"), Tone::Bad, cx),
        }
    }

    /// `u` / `D` on the selected record.
    pub(super) fn request_manage(&mut self, action: ManageAction, cx: &mut Context<Self>) {
        let Some(r) = self.selected_record().cloned() else {
            return;
        };
        let request = if r.kind == Kind::Mcp && action == ManageAction::Remove {
            manage::mcp_remove_request(&r, &self.cwd)
        } else if r.kind == Kind::Plugin && action == ManageAction::Remove {
            // The agent's own uninstall; agents without one show steps instead.
            manage::plugin_request(&r, "remove").ok_or_else(|| {
                manage::plugin_steps(&r)
                    .map(|steps| steps.reason)
                    .unwrap_or_else(|| t("desktop.cannotManage"))
            })
        } else {
            manage::request(&r, action).ok_or_else(|| t("desktop.cannotManage"))
        };
        match request {
            Ok(request) => self.start_manage(request, cx),
            Err(message) => self.show_toast(message, Tone::Bad, cx),
        }
    }

    /// `T` on a plugin: disable it while it is on, enable it while it is off.
    pub(super) fn request_plugin_toggle(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.selected_record().cloned() else {
            return;
        };
        if r.kind != Kind::Plugin {
            return;
        }
        match manage::plugin_toggle_request(&r) {
            Some(request) => self.start_manage(request, cx),
            None => {
                let message = manage::plugin_steps(&r)
                    .map(|steps| steps.reason)
                    .unwrap_or_else(|| t("desktop.cannotManage"));
                self.show_toast(message, Tone::Bad, cx);
            }
        }
    }

    /// Step 1 of every manage action: the dry run.
    pub(super) fn start_manage(&mut self, request: ManageRequest, cx: &mut Context<Self>) {
        let job = runner::plan(self.cli.clone(), request.args.clone());
        self.overlay = Overlay::Manage(Flow {
            request,
            job,
            executing: false,
            settled: false,
            link_only: false,
        });
        self.ensure_ticking(cx);
        cx.notify();
    }

    /// Step 2, only after the user confirmed the plan.
    pub(super) fn confirm_manage(&mut self, cx: &mut Context<Self>) {
        let cli = self.cli.clone();
        if let Overlay::Manage(flow) = &mut self.overlay {
            if let (false, Phase::Planned(plan)) = (flow.executing, flow.job.phase()) {
                // Links, config edits and dedupe run natively: no tool to find.
                flow.link_only = plan.native() || plan.dedupe.is_some();
                flow.job = runner::execute(cli, flow.request.args.clone());
                flow.executing = true;
                flow.settled = false;
            }
        }
        self.ensure_ticking(cx);
        cx.notify();
    }

    pub(super) fn stop_manage(&mut self) {
        if let Overlay::Manage(flow) = &self.overlay {
            flow.job.stop();
        }
    }

    /// Settles a finished manage job: toast, and a rescan after `--yes`.
    pub(super) fn poll_manage(&mut self, cx: &mut Context<Self>) {
        let Overlay::Manage(flow) = &mut self.overlay else {
            return;
        };
        if flow.settled {
            return;
        }
        let phase = flow.job.phase();
        let label = flow.request.label.clone();
        match phase {
            Phase::Planning | Phase::Running { .. } => {}
            Phase::Planned(_) | Phase::PlanFailed(_) => flow.settled = true,
            Phase::Finished(finish) => {
                flow.settled = true;
                let (key, tone) = match finish.status {
                    Status::Done => ("desktop.resultDone", Tone::Good),
                    Status::Partial if runner::is_check(&flow.request.args) => {
                        ("desktop.updates.partial", Tone::Normal)
                    }
                    Status::Partial => ("desktop.resultPartial", Tone::Bad),
                    Status::Failed => ("desktop.resultFailed", Tone::Bad),
                    Status::Cancelled if runner::is_check(&flow.request.args) => {
                        ("desktop.updates.cancelled", Tone::Normal)
                    }
                    Status::Cancelled => ("desktop.resultCancelled", Tone::Bad),
                };
                // The CLI caches each check and drops updated skills from
                // that cache; this run's own result wins if the cache could
                // not be written.
                if let Some(check) = finish.check.clone() {
                    self.updates = Some(check);
                }
                if let Some(cached) = crate::updates::load() {
                    let newer = self
                        .updates
                        .as_ref()
                        .is_none_or(|u| cached.checked_at >= u.checked_at);
                    if newer {
                        self.updates = Some(cached);
                    }
                }
                // The tool may have changed something even when it failed.
                self.rescan(cx);
                self.show_toast(tf(key, &[&label]), tone, cx);
            }
        }
    }

    pub(super) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Overlay::Manage(flow) = &self.overlay {
            if flow.executing && !flow.settled {
                // Running: closing would hide progress; Stop first.
                return;
            }
        }
        self.overlay = Overlay::None;
        window.focus(&self.focus);
        cx.notify();
    }
}
