"""Fixed host-owned Blender operation. No caller-supplied script or scene."""
import bpy

scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.device = 'CPU'
scene.cycles.samples = 4
scene.cycles.use_denoising = False
scene.render.resolution_x = 320
scene.render.resolution_y = 180
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = 'PNG'
scene.render.image_settings.color_mode = 'RGB'
scene.render.image_settings.color_depth = '8'
# Blender resolves // against the blend location. Use the host-owned working directory.
import os
scene.render.filepath = os.path.abspath("preview.png")
bpy.ops.render.render(write_still=True)
