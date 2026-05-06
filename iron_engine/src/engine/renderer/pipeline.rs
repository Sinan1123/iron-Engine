#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPipelineKind {
    ForwardOpaque,
    ForwardTransparent,
    DepthOnly,
    PostProcess,
}

#[derive(Debug, Clone)]
pub struct RenderPipelineDesc {
    pub name: String,
    pub kind: RenderPipelineKind,
}

impl RenderPipelineDesc {
    pub fn new(name: impl Into<String>, kind: RenderPipelineKind) -> Self {
        Self {
            name: name.into(),
            kind,
        }
    }
}