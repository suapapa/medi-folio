use chrono::Local;
use claim_domain::kcd::{DiagnosisSegment, parse_diagnosis_chips};
use claim_domain::models::JobStatus;
use gpui_kit::component::empty::{
    Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::select::{SearchableVec, Select, SelectItem, SelectState};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{Icon, IconName, IndexPath, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceItem {
    pub id: String,
    pub title: SharedString,
}

impl SelectItem for ChoiceItem {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.id
    }

    fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty()
            || self.title.to_lowercase().contains(&q)
            || self.id.to_lowercase().contains(&q)
    }
}

pub fn choice_item(id: impl Into<String>, title: impl Into<SharedString>) -> ChoiceItem {
    ChoiceItem {
        id: id.into(),
        title: title.into(),
    }
}

pub fn new_choice_select(
    items: Vec<ChoiceItem>,
    selected_id: &str,
    searchable: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SelectState<SearchableVec<ChoiceItem>>> {
    let selected_ix = items
        .iter()
        .position(|item| item.id == selected_id)
        .map(IndexPath::new);
    cx.new(|cx| {
        SelectState::new(SearchableVec::new(items), selected_ix, window, cx).searchable(searchable)
    })
}

pub fn sync_choice_select(
    select: &Entity<SelectState<SearchableVec<ChoiceItem>>>,
    items: Option<Vec<ChoiceItem>>,
    selected_id: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let expected = selected_id.to_string();
    let current = select
        .read(cx)
        .selected_value()
        .cloned()
        .unwrap_or_default();
    if let Some(items) = items {
        select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(items), window, cx);
            sel.set_selected_value(&expected, window, cx);
        });
    } else if current != expected {
        select.update(cx, |sel, cx| {
            sel.set_selected_value(&expected, window, cx);
        });
    }
}

pub fn choice_select(
    state: &Entity<SelectState<SearchableVec<ChoiceItem>>>,
) -> Select<SearchableVec<ChoiceItem>> {
    Select::new(state).small()
}

pub fn eid(prefix: &str, key: impl std::fmt::Display) -> ElementId {
    ElementId::Name(SharedString::from(format!("{prefix}-{key}")))
}

pub fn muted_label(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(text.into())
}

pub fn page_header(
    title: impl Into<SharedString>,
    description: Option<SharedString>,
    theme: &Theme,
) -> Div {
    v_flex()
        .gap_1()
        .w_full()
        .min_w_0()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.foreground)
                .child(title.into()),
        )
        .when_some(description, |el, desc| {
            el.child(muted_label(desc, theme).w_full().min_w_0())
        })
}

pub fn section(id: ElementId, title: impl IntoElement) -> GroupBox {
    GroupBox::new()
        .id(id)
        .outline()
        .w_full()
        .min_w_0()
        .title(title)
}

pub fn surface(id: ElementId) -> GroupBox {
    GroupBox::new().id(id).fill().w_full().min_w_0()
}

pub fn empty_state(title: impl Into<SharedString>, description: Option<SharedString>) -> Empty {
    let mut header = EmptyHeader::new()
        .media(
            EmptyMedia::new()
                .with_variant(EmptyMediaVariant::Icon)
                .child(Icon::new(IconName::Inbox)),
        )
        .title(EmptyTitle::new().child(title.into()));
    if let Some(desc) = description {
        header = header.description(EmptyDescription::new().child(desc));
    }
    Empty::new().header(header)
}

pub fn status_tag(status: JobStatus) -> Tag {
    let base = match status {
        JobStatus::Queued => Tag::secondary(),
        JobStatus::Classifying | JobStatus::Extracting => Tag::info(),
        JobStatus::Done => Tag::success(),
        JobStatus::Failed => Tag::danger(),
    };
    base.small().child(status.korean_label())
}

pub fn kcd_diagnosis_row(prefix: &str, diagnosis: Option<&str>, theme: &Theme) -> Stateful<Div> {
    let segments = parse_diagnosis_chips(diagnosis);
    h_flex()
        .id(eid("diag-row", prefix))
        .gap_1p5()
        .flex_wrap()
        .items_center()
        .children(segments.into_iter().enumerate().map(|(ix, seg)| {
            match seg {
                DiagnosisSegment::Text(txt) => div()
                    .id(eid("diag-txt", format!("{prefix}-{ix}")))
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(txt)
                    .into_any_element(),
                DiagnosisSegment::KcdChip { code, description } => h_flex()
                    .id(eid("diag-chip", format!("{prefix}-{ix}")))
                    .gap_1()
                    .items_center()
                    .px_2()
                    .py_0p5()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .child(
                        div()
                            .px_1()
                            .rounded(px(3.))
                            .bg(theme.primary.opacity(0.14))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.primary)
                            .child("KCD"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(code),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(description),
                    )
                    .into_any_element(),
            }
        }))
}

pub fn format_relative_time(iso: &str) -> String {
    if iso.trim().is_empty() {
        return String::new();
    }
    let Ok(naive) = chrono::NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S") else {
        return iso.replace('T', " ");
    };
    let now = Local::now().naive_local();
    let diff = now.signed_duration_since(naive);
    let secs = diff.num_seconds();
    if secs < 45 {
        return "방금 전".to_string();
    }
    if secs < 3600 {
        return format!("{}분 전", secs / 60);
    }
    if naive.date() == now.date() {
        return format!("오늘 {}", naive.format("%H:%M"));
    }
    naive.format("%Y.%m.%d %H:%M").to_string()
}
