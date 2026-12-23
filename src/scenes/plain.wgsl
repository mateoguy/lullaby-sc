fn scene(uv: vec2f) -> vec3f { return select(u.tint.rgb, vec3f(0.94, 0.94, 0.96), u.snow.z > 0.5); }
