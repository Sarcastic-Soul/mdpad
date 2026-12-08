fn main() -> anyhow::Result<()> {
    let init = r##"%%{init: {"theme":"base","htmlLabels":false,"flowchart":{"htmlLabels":false},"themeVariables":{"background":"#1e1e2e","primaryColor":"#313244","primaryTextColor":"#cdd6f4","primaryBorderColor":"#89b4fa","lineColor":"#a6adc8","fontFamily":"sans-serif"}}}%%"##;
    for src in [
        "flowchart LR\n A[Open file] --> B{Changed?}\n B -- yes --> C[Re-parse]\n B -- no --> D[Idle]",
        "sequenceDiagram\n participant U as User\n participant E as Editor\n U->>E: types\n E-->>U: view",
    ] {
        let t = std::time::Instant::now();
        let svg = merman::Renderer::new().render_svg(&format!("{init}\n{src}"))?;
        let s = svg.svg();
        println!(
            "ms={} len={} foreignObject={} text={} has_init_color={} head={}",
            t.elapsed().as_millis(),
            s.len(),
            s.contains("foreignObject"),
            s.matches("<text").count(),
            s.contains("#313244") || s.contains("313244"),
            &s[..s.len().min(160)]
        );
    }
    std::fs::write(
        "/tmp/mermaid-probe.svg",
        merman::Renderer::new()
            .render_svg("flowchart LR\n A --> B")?
            .svg(),
    )?;
    Ok(())
}
