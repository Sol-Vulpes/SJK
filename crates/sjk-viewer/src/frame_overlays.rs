//! Depth-sampling world accents precede HUD/text in a read-only depth pass.
use crate::GpuState;

impl GpuState {
    /// Whether the image the 2D layer draws into can be read by a shader this frame, for
    /// the acrylic backdrops' blur (`ui_renderer/backdrop.rs`): a post-processing
    /// intermediate always can; the swapchain's image (or a world shot's) when it was made
    /// with that use (Vulkan and Metal surfaces allow it, DirectX 12's do not) and its 2D
    /// view holds display values.
    pub(crate) fn hud_target_sampleable(&self) -> bool {
        #[cfg(test)]
        if crate::world_shot::BACKDROP_OFF.with(std::cell::Cell::get) {
            return false;
        }
        if self
            .post_aa
            .as_ref()
            .is_some_and(|aa| aa.hud_target_is_intermediate())
        {
            return true;
        }
        let usage = match (&self.context.surface, &self.headless_frame) {
            (Some(_), _) => self.configuration.usage,
            (None, Some(texture)) => texture.usage(),
            (None, None) => return false,
        };
        usage.contains(wgpu::TextureUsages::TEXTURE_BINDING)
            && (self.context.ui_direct || !self.context.format.is_srgb())
    }

    /// Filter the completed scene after flares. Whether a 2D layer goes over it: then
    /// [`Self::draw_hud_layer`] finishes the frame, else it is finished here.
    pub(crate) fn draw_frame_overlays(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        output: &wgpu::TextureView,
        cluster: Option<usize>,
        visibility: Option<&sjk_bsp::Visibility>,
    ) -> bool {
        // The game menu, the ghost editor's path, the report and note dialog and a world
        // note's selection also show over a map explored without a server.
        let hud = self.live_session.is_some()
            || self.demo_session.is_some()
            || self.game_menu
            || self.map_edit_panel_shown()
            || self.ghost.editor.is_some()
            || self.text_dialog.is_open()
            || self.world_notes.highlight().is_some()
            || self.entity_view.active()
            || self.console.as_ref().is_some_and(|c| c.is_open())
            || !self.console_layer.is_empty()
            || self.client_menu.as_ref().is_some_and(|m| m.is_visible())
            || self.frame_timings.drawn();
        // A world shot's made-up scoreboard, quick wheel, banners, chat box and pings
        // draw without a session.
        #[cfg(test)]
        let hud = hud
            || self.chat.for_shot
            || self.scoreboard.showing_shot()
            || self.quick_wheel.shown_without_a_game()
            || self.unlock_toast.pending() > 0
            || self.world_pings.forced
            || self.status_bar.drawn()
            || self.scope.binoculars_for_shot.is_some();
        let hyperspace = self.local_prediction.hyperspace_shade();
        let flares = hyperspace.is_none()
            && !self.world_hidden
            && self.world_materials.has_flares()
            && self.geometry.environment.data.control[3] != 0.;
        let brushes = self.brush_view.active();
        if !hud && !flares && !brushes && self.post_aa.is_none() && self.render_scale.is_none() {
            return false;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("SJK flares and overlays"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    // cg_view.c:1647-1649 / RB_Hyperspace: replace the world,
                    // but retain the ordinary HUD pass over the grey flash.
                    load: hyperspace.map_or(wgpu::LoadOp::Load, |c| {
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: c,
                            g: c,
                            b: c,
                            a: 1.0,
                        })
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth.view,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if flares {
            self.world_materials.draw_flares(
                &mut pass,
                &crate::world_materials::FrameDraw {
                    camera: &self.camera_bind_group,
                    vertices: &self.geometry.vertex_buffer,
                    indices: &self.geometry.index_buffer,
                    instances: &self.actor_instance_buffer,
                    mover_ranges: &self.mover_instance_ranges,
                    source_cluster: cluster,
                    visibility,
                    entities: &[],
                },
                &self.depth.sample_bind_group,
            );
        }
        // In-world, so before FXAA and the unfiltered HUD layer.
        self.brush_view.draw(&mut pass, &self.camera_bind_group);
        if !self.screenshots.wants_no_hud() {
            self.ground_hud.draw(
                &mut pass,
                &self.depth.sample_bind_group,
                &self.text_bind_group,
            );
        }
        drop(pass);
        if let Some(scale) = &self.render_scale {
            scale.draw(
                encoder,
                self.post_aa.as_ref().map_or(output, |aa| &aa.scene),
            );
        }
        if let Some(aa) = &self.post_aa {
            aa.draw_scene(encoder, output);
        }
        if !hud && let Some(aa) = &self.post_aa {
            aa.draw_display(encoder, output);
        }
        hud
    }

    /// Draw the untouched HUD and text over the filtered scene into the final colour.
    pub(crate) fn draw_hud_layer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        output_ui: &wgpu::TextureView,
        text: u32,
        classic_text: u32,
    ) {
        let hud_target = self
            .post_aa
            .as_ref()
            .map_or(output_ui, |aa| aa.hud_target(output_ui));
        // Acrylic: the frame as it stands, blurred round the backdrops the 2D layer draws,
        // before it draws over it (`ui_renderer/backdrop.rs`). Its own GPU section.
        if self.ui_shapes.backdrop_used() {
            if let Some(phases) = &self.gpu_phases {
                phases.mark(encoder, "overlays+post+hud");
            }
            self.ui_shapes
                .encode_backdrop(&self.device, encoder, hud_target);
            if let Some(phases) = &self.gpu_phases {
                phases.mark(encoder, "ui-backdrop");
            }
        }
        // The 2D layer draws display values through a UNORM view (`ui_target.rs`),
        // so it gets its own pass after the linear world and its resolve.
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("SJK unfiltered HUD after FXAA"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hud_target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self
                    .render_scale
                    .as_ref()
                    .map_or(&self.depth.view, |scale| &scale.hud_depth.view),
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.hud_pipeline);
        pass.set_bind_group(0, &self.hud_bind_group, &[]);
        match self.hud_scissors {
            None => pass.draw(0..3, 0..1),
            Some(rectangles) => {
                for [x, y, width, height] in rectangles.into_iter().flatten() {
                    pass.set_scissor_rect(x, y, width, height);
                    pass.draw(0..3, 0..1);
                }
                pass.set_scissor_rect(0, 0, self.configuration.width, self.configuration.height);
            }
        }
        // Under every 2D shape, so the card sits over the ring.
        self.card_outline.draw(
            &mut pass,
            [self.configuration.width, self.configuration.height],
        );
        self.menu_hud.draw(&mut pass);
        self.ui_shapes.draw(&mut pass);
        if let Some(mask) = &self.scope_mask {
            mask.draw(&mut pass);
        }
        // Menu and chat game fonts sit under the Inter console and HUD text,
        // as they did when every surface shared one buffer.
        self.game_fonts
            .draw(&mut pass, &self.text_pipeline, &self.sdf_text_pipeline);
        if text != 0 {
            pass.set_pipeline(&self.text_pipeline);
            pass.set_bind_group(0, &self.text_bind_group, &[]);
            pass.set_vertex_buffer(0, self.text_vertex_buffer.buffer().slice(..));
            pass.draw(0..text, 0..1);
        }
        if classic_text != 0
            && let Some(group) = &self.classic_text_bind_group
        {
            pass.set_pipeline(if self.classic_text_sdf {
                &self.sdf_text_pipeline
            } else {
                &self.text_pipeline
            });
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, self.classic_text_vertex_buffer.buffer().slice(..));
            pass.draw(0..classic_text, 0..1);
        }
        // The console's character set goes last so the console covers all text.
        self.game_fonts
            .draw_console(&mut pass, &self.text_pipeline, &self.sdf_text_pipeline);
        // The classic console's background, then its text, over everything else.
        self.console_layer.draw(
            &mut pass,
            crate::console_backdrop::TextDraw {
                pipeline: &self.text_pipeline,
                sdf_pipeline: &self.sdf_text_pipeline,
                inter: &self.text_bind_group,
                console: self.game_fonts.console_atlas(),
                families: self.game_fonts.sjk_atlases(),
            },
        );
        drop(pass);

        if let Some(aa) = &self.post_aa {
            aa.draw_display(encoder, output);
        }
    }
}
