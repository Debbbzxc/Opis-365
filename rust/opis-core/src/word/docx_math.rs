use super::html::escape_html;

pub(super) struct OmmlNode {
    pub(super) name: String,
    pub(super) children: Vec<OmmlNode>,
    pub(super) text: String,
}

pub(super) struct OmmlBuilder {
    pub(super) is_para: bool,
    pub(super) stack: Vec<OmmlNode>,
}

impl OmmlBuilder {
    pub(super) fn new(root_name: &str, is_para: bool) -> Self {
        Self {
            is_para,
            stack: vec![OmmlNode {
                name: root_name.to_string(),
                children: Vec::new(),
                text: String::new(),
            }],
        }
    }

    pub(super) fn push_start(&mut self, name: &str) {
        self.stack.push(OmmlNode {
            name: name.to_string(),
            children: Vec::new(),
            text: String::new(),
        });
    }

    pub(super) fn push_empty(&mut self, name: &str) {
        if let Some(top) = self.stack.last_mut() {
            top.children.push(OmmlNode {
                name: name.to_string(),
                children: Vec::new(),
                text: String::new(),
            });
        }
    }

    pub(super) fn push_text(&mut self, t: &str) {
        if let Some(top) = self.stack.last_mut() {
            top.text.push_str(t);
        }
    }

    pub(super) fn pop_end(&mut self) -> Option<OmmlNode> {
        let node = self.stack.pop()?;
        if let Some(parent) = self.stack.last_mut() {
            parent.children.push(node);
            None
        } else {
            Some(node)
        }
    }
}

fn find_child<'a>(node: &'a OmmlNode, name: &str) -> Option<&'a OmmlNode> {
    node.children.iter().find(|c| c.name == name)
}

fn render_node(node: &OmmlNode, plain_out: &mut String) -> String {
    match node.name.as_str() {
        "t" => {
            plain_out.push_str(&node.text);
            escape_html(&node.text)
        }
        "f" => {
            let num = find_child(node, "num")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            plain_out.push('/');
            let den = find_child(node, "den")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            format!(
                "<span style=\"display:inline-flex;flex-direction:column;vertical-align:middle;text-align:center;font-size:0.88em;margin:0 2pt;\"><span style=\"border-bottom:0.75pt solid currentColor;padding:0 2pt;\">{num}</span><span style=\"padding:0 2pt;\">{den}</span></span>"
            )
        }
        "sSup" => {
            let base = find_child(node, "e")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            plain_out.push('^');
            let sup = find_child(node, "sup")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            format!("{base}<sup>{sup}</sup>")
        }
        "sSub" => {
            let base = find_child(node, "e")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            plain_out.push('_');
            let sub = find_child(node, "sub")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            format!("{base}<sub>{sub}</sub>")
        }
        "sSubSup" => {
            let base = find_child(node, "e")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            let sub = find_child(node, "sub")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            let sup = find_child(node, "sup")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            format!("{base}<sub>{sub}</sub><sup>{sup}</sup>")
        }
        "rad" => {
            let deg = find_child(node, "deg")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            let base = find_child(node, "e")
                .map(|n| render_node(n, plain_out))
                .unwrap_or_default();
            if deg.trim().is_empty() {
                format!("&radic;({base})")
            } else {
                format!("<sup>{deg}</sup>&radic;({base})")
            }
        }
        "d" => {
            let inner: String = node
                .children
                .iter()
                .filter(|c| c.name == "e")
                .map(|c| render_node(c, plain_out))
                .collect::<Vec<_>>()
                .join(", ");
            format!("({inner})")
        }
        _ => {
            let mut out = String::new();
            if !node.text.is_empty() {
                plain_out.push_str(&node.text);
                out.push_str(&escape_html(&node.text));
            }
            for c in &node.children {
                out.push_str(&render_node(c, plain_out));
            }
            out
        }
    }
}

pub(super) fn render_omml_html(node: &OmmlNode, is_para: bool, plain_out: &mut String) -> String {
    let inner = render_node(node, plain_out);
    if inner.trim().is_empty() {
        return String::new();
    }
    if is_para {
        format!("<div class=\"docx-math-block\">{inner}</div>")
    } else {
        format!("<span class=\"docx-math\">{inner}</span>")
    }
}
