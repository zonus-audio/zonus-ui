//! The shared wgpu timeline renderer of the GUI spike, copied from the spike,
//! wgpu 30 only.
//!
//! It is the spike's code, kept as it was so that the bench measures what the spike measured; the
//! Zonus timeline of P6 replaces it. Only the wgpu 27 module and its features are gone, and the
//! lints the zonus-ui workspace checks are met.
//!
//! The renderer draws lanes, bar lines, clips with waveforms and the playhead into whatever render
//! pass the toolkit hands it, with the viewport set to the timeline's rectangle. Clip names are
//! not drawn here: [`layout::labels`] says where they go, and each toolkit draws them itself.

pub mod layout;

pub mod v30 {
    pub use wgpu;

    mod compat {
        use super::wgpu;

        pub type VertexBuffers<'a> = Vec<Option<wgpu::VertexBufferLayout<'a>>>;

        pub fn vertex_buffers(layout: Option<wgpu::VertexBufferLayout<'_>>) -> VertexBuffers<'_> {
            layout.into_iter().map(Some).collect()
        }

        pub fn pipeline_layout(
            device: &wgpu::Device,
            layout: &wgpu::BindGroupLayout,
        ) -> wgpu::PipelineLayout {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("timeline"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            })
        }

        pub fn render_pipeline(
            device: &wgpu::Device,
            label: &str,
            layout: &wgpu::PipelineLayout,
            vertex: wgpu::VertexState<'_>,
            fragment: wgpu::FragmentState<'_>,
            sample_count: u32,
        ) -> wgpu::RenderPipeline {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex,
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    ..Default::default()
                },
                fragment: Some(fragment),
                multiview_mask: None,
                cache: None,
            })
        }

        #[cfg(test)]
        pub fn wait(device: &wgpu::Device) {
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("device poll");
        }

        #[cfg(test)]
        pub fn read_mapped(slice: wgpu::BufferSlice<'_>) -> Vec<u8> {
            slice.get_mapped_range().expect("mapped range").to_vec()
        }
    }

    include!("renderer.rs");
}
