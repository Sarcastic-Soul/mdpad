//! Mermaid diagrams in the markdown preview.
//!
//! A ```` ```mermaid ```` code block is rendered to SVG by `merman` (pure Rust,
//! no browser) and shown as an image. Diagram colors follow the app theme
//! through a Mermaid `%%{init}%%` directive. Results are cached by theme and
//! source, so unchanged diagrams are not rendered again while typing.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gpui_kit::component::{
    ActiveTheme as _,
    text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast},
};
use gpui_kit::*;

/// Diagrams kept in the cache. Old entries are dropped past this.
const CACHE_LIMIT: usize = 64;

#[derive(Clone)]
struct MermaidNode {
    source: String,
}

enum Rendered {
    Image {
        image: Arc<Image>,
        width: f32,
        height: f32,
    },
    Error(String),
}

#[derive(Clone, Default)]
pub struct MermaidPlugin {
    cache: Arc<Mutex<HashMap<String, Arc<Rendered>>>>,
}

impl MarkdownPlugin for MermaidPlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "mermaid"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Code(code) = node else {
            return None;
        };
        if code.lang.as_deref()?.trim() != "mermaid" {
            return None;
        }
        Some(
            MarkdownNode::new(
                "mermaid",
                MermaidNode {
                    source: code.value.clone(),
                },
            )
            .text(code.value.clone())
            .accessibility_label("Mermaid diagram")
            .markdown(
                cx.node_source(node)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("```mermaid\n{}\n```", code.value)),
            ),
        )
    }

    fn render(&self, node: &MarkdownNode, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let source = node
            .data::<MermaidNode>()
            .map(|node| node.source.clone())
            .unwrap_or_default();
        let theme = cx.theme();
        let directive = init_directive(
            theme.background,
            theme.secondary,
            theme.foreground,
            theme.border,
            theme.muted_foreground,
            theme.primary,
            &theme.font_family,
        );
        let key = format!("{directive}\n{source}");
        let rendered = self.rendered(&key);

        div()
            .w_full()
            .my_2()
            .p_3()
            .flex()
            .justify_center()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .child(match rendered.as_ref() {
                Rendered::Image {
                    image,
                    width,
                    height,
                } => img(image.clone())
                    .object_fit(ObjectFit::Contain)
                    .max_w_full()
                    .w(px(*width))
                    .h(px(*height))
                    .into_any_element(),
                Rendered::Error(message) => v_flex_error(message, &source, cx),
            })
    }
}

impl MermaidPlugin {
    fn rendered(&self, key: &str) -> Arc<Rendered> {
        if let Some(hit) = self.cache.lock().unwrap().get(key) {
            return hit.clone();
        }
        let rendered = Arc::new(render_svg(key));
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key.to_string(), rendered.clone());
        rendered
    }
}

fn render_svg(source: &str) -> Rendered {
    match merman::Renderer::new().render_svg(source) {
        Ok(output) => {
            let svg = output.svg().to_string();
            let (width, height) = svg_size(&svg).unwrap_or((600., 400.));
            Rendered::Image {
                image: Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())),
                width,
                height,
            }
        }
        Err(err) => Rendered::Error(err.to_string()),
    }
}

fn v_flex_error(message: &str, source: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(theme.danger)
                .child(format!("Could not draw this diagram: {message}")),
        )
        .child(
            div()
                .font_family(theme.mono_font_family.clone())
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(source.to_string()),
        )
        .into_any_element()
}

/// Mermaid `base` theme with colors taken from the app theme.
fn init_directive(
    background: Hsla,
    surface: Hsla,
    text: Hsla,
    border: Hsla,
    muted: Hsla,
    accent: Hsla,
    font: &str,
) -> String {
    let (background, surface, text, border, muted, accent) = (
        hex(background),
        hex(surface),
        hex(text),
        hex(border),
        hex(muted),
        hex(accent),
    );
    let font = font.replace('"', "");
    format!(
        r#"%%{{init: {{"theme":"base","htmlLabels":false,"flowchart":{{"htmlLabels":false}},"themeVariables":{{"background":"{background}","mainBkg":"{surface}","primaryColor":"{surface}","primaryTextColor":"{text}","primaryBorderColor":"{accent}","secondaryColor":"{surface}","tertiaryColor":"{background}","lineColor":"{muted}","textColor":"{text}","nodeBorder":"{accent}","clusterBkg":"{background}","clusterBorder":"{border}","edgeLabelBackground":"{background}","actorBkg":"{surface}","actorBorder":"{accent}","actorTextColor":"{text}","actorLineColor":"{muted}","signalColor":"{muted}","signalTextColor":"{text}","labelBoxBkgColor":"{surface}","labelBoxBorderColor":"{border}","labelTextColor":"{text}","noteBkgColor":"{surface}","noteBorderColor":"{border}","noteTextColor":"{text}","fontFamily":"{font}, sans-serif"}}}}}}%%"#
    )
}

fn hex(color: Hsla) -> String {
    let rgba: Rgba = color.into();
    format!(
        "#{:02x}{:02x}{:02x}",
        (rgba.r.clamp(0., 1.) * 255.).round() as u8,
        (rgba.g.clamp(0., 1.) * 255.).round() as u8,
        (rgba.b.clamp(0., 1.) * 255.).round() as u8,
    )
}

/// Width and height of an SVG from its root tag (`width`/`height`, or `viewBox`).
fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let start = svg.find("<svg")?;
    let tag = &svg[start..start + svg[start..].find('>')?];
    let attr = |name: &str| -> Option<&str> {
        let needle = format!(" {name}=\"");
        let from = tag.find(&needle)? + needle.len();
        Some(&tag[from..from + tag[from..].find('"')?])
    };
    let number = |value: &str| value.trim_end_matches("px").parse::<f32>().ok();

    let from_attrs = attr("width")
        .and_then(number)
        .zip(attr("height").and_then(number));
    let from_view_box = attr("viewBox").and_then(|view_box| {
        let parts: Vec<f32> = view_box
            .split(|ch: char| ch == ' ' || ch == ',')
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse().ok())
            .collect();
        (parts.len() == 4).then(|| (parts[2], parts[3]))
    });
    from_attrs
        .or(from_view_box)
        .filter(|(width, height)| *width > 0. && *height > 0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn svg_size_reads_attributes_then_view_box() {
        assert_eq!(
            svg_size(r#"<svg width="120" height="80px">"#),
            Some((120., 80.))
        );
        assert_eq!(
            svg_size(r#"<svg width="100%" viewBox="0 0 300 150">"#),
            Some((300., 150.))
        );
        assert_eq!(svg_size("<div>"), None);
    }

    #[::core::prelude::v1::test]
    fn hex_formats_colors() {
        assert_eq!(hex(Hsla::black()), "#000000");
        assert_eq!(hex(Hsla::white()), "#ffffff");
    }
}
