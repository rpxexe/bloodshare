// The blood in the orb. What is drawn under this is the plain picture for a machine without a
// graphics card: a fill that moves to its level. Its upper edge is read here, so both show the
// same level at every moment.
//
// Parameters: how fast it goes, how much it moves, its three colours, dark to bright, and for how
// many seconds it has moved.

const TAU: f32 = 6.2831853;

fn tint(first: u32) -> vec3<f32> {
    return rune_linear_to_srgb(vec3<f32>(rune_param(first), rune_param(first + 1u), rune_param(first + 2u)));
}

fn chance(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.547);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let at = fract(p);
    let soft = at * at * (3.0 - 2.0 * at);
    let above = mix(chance(cell), chance(cell + vec2<f32>(1.0, 0.0)), soft.x);
    let below = mix(chance(cell + vec2<f32>(0.0, 1.0)), chance(cell + vec2<f32>(1.0, 1.0)), soft.x);
    return mix(above, below, soft.y);
}

fn cloud(p: vec2<f32>) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.1 + 7.3) * 0.3 + noise(p * 4.3 + 1.7) * 0.15;
}

// Where the plain picture begins, from the top, as a share of its height.
fn surface() -> f32 {
    var above = 0.0;
    var below = 1.0;
    for (var turn = 0; turn < 9; turn = turn + 1) {
        let middle = (above + below) * 0.5;
        if (rune_sample(vec2<f32>(0.5, middle)).a > 0.5) {
            below = middle;
        } else {
            above = middle;
        }
    }
    return below;
}

// One beat and its echo.
fn thump(at: f32) -> f32 {
    let first = exp(-pow((at - 0.12) * 13.0, 2.0));
    let second = exp(-pow((at - 0.34) * 11.0, 2.0));
    return first + second * 0.55;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - 1.0;
    let far = length(p);
    let edge = 2.0 / max(u_rune.pixel_size.x, 1.0);
    let inside = 1.0 - smoothstep(1.0 - edge, 1.0, far);
    if (inside <= 0.0) {
        return vec4<f32>(0.0);
    }
    let pace = clamp(rune_param(0u), 0.0, 1.0);
    let moves = rune_param(1u);
    let time = rune_param(14u);
    let deep = tint(2u);
    let blood = tint(6u);
    let bright = tint(10u);

    // A slow heart beats every 1.2 seconds. As it gets faster, beats grow in between.
    let turn = time / 1.2;
    let beat = moves * max(thump(fract(turn)), thump(fract(turn + 0.5)) * smoothstep(0.25, 0.8, pace));

    // The surface is a disc, seen a little from above.
    let level = surface() * 2.0 - 1.0;
    let half_width = sqrt(max(1.0 - level * level, 0.0001));
    let across = clamp(p.x / half_width, -1.0, 1.0);
    let depth = 0.13 * half_width * sqrt(max(1.0 - across * across, 0.0));
    // Blood is heavy: even at full speed a wave is a few hundredths of the ball.
    let swell = moves * (0.004 + 0.020 * pace) * smoothstep(0.0, 0.35, half_width);
    let near_wave = swell * (sin(p.x * 5.0 - time * 1.9) + 0.6 * sin(p.x * 9.0 + time * 2.7))
        + beat * 0.007 * cos(p.x * 7.0);
    let far_wave = swell * 0.6 * (sin(p.x * 6.0 + time * 1.5 + 2.0) + 0.5 * sin(p.x * 11.0 - time * 2.1));
    let front = level + depth + near_wave;
    let back = min(level - depth + far_wave, front);
    let body = smoothstep(front - edge, front + edge, p.y);
    let top = smoothstep(back - edge, back + edge, p.y) * (1.0 - body);
    if (body + top <= 0.0) {
        return vec4<f32>(0.0);
    }

    // The body is so dense that hardly any light comes through. What does gathers low in the
    // middle, and along the bottom of the glass in a crescent.
    let under = max(p.y - front, 0.0);
    let drift = vec2<f32>(time * 0.05, -time * 0.035) * moves;
    let swirl = cloud(p * vec2<f32>(2.2, 2.8) + drift + vec2<f32>(0.0, cloud(p * 1.7 - drift) * 1.6));
    let vein = exp(-abs(cloud(p * 2.6 - drift * 1.4 + swirl) - 0.5) * 34.0);
    let at = p - vec2<f32>(0.06, 0.52);
    let gather = exp(-dot(at * vec2<f32>(1.0, 1.35), at * vec2<f32>(1.0, 1.35)) * 3.4);
    var color = deep * (0.30 + 0.55 * swirl);
    color = mix(color, blood, clamp(gather * (0.55 + 0.45 * swirl) + beat * gather * 0.35, 0.0, 1.0));
    color = color + blood * vein * (0.06 + 0.13 * gather);
    // It is darkest right under the surface.
    color = color * (1.0 - 0.72 * exp(-under * 5.5));
    // And dark where the ball turns away, but for the crescent.
    color = color * (1.0 - 0.80 * smoothstep(0.62, 1.0, far));
    let way = dot(p / max(far, 0.001), vec2<f32>(0.10, 0.995));
    let crescent = exp(-pow((far - 0.86) * 15.0, 2.0)) * smoothstep(0.60, 0.98, way) * smoothstep(0.05, 0.4, under);
    color = color + mix(blood, bright, crescent) * crescent * (0.95 + 0.25 * beat);
    let rim = exp(-pow((far - 0.955) * 34.0, 2.0)) * smoothstep(-0.1, 0.7, way) * step(0.0, p.y - front);
    color = color + blood * rim * 0.55;

    // Now and then a tiny bubble rises, a point of light on its upper left.
    for (var index = 0; index < 4; index = index + 1) {
        let own = f32(index);
        let pick = chance(vec2<f32>(own, 3.0));
        let risen = fract(time * (0.07 + 0.05 * pick) + pick * 5.0) * 2.2;
        if (risen > 1.0 || pace < 0.15 || u_rune.pixel_size.x < 120.0) {
            continue;
        }
        let x = (chance(vec2<f32>(own, 9.0)) - 0.5) * 0.9 + 0.02 * sin(time * 2.0 + own);
        let place = vec2<f32>(x, mix(0.85, front, risen));
        let glint = smoothstep(0.011 + 0.005 * pick, 0.0, length(p - place));
        color = color + bright * glint * 0.75 * moves * step(front + 0.02, place.y);
    }

    // Where the surface meets the glass in front it is one thin lit line.
    let lip = exp(-pow((p.y - front - 0.004) * 120.0, 2.0)) * (0.30 + 0.70 * smoothstep(1.0, 0.15, abs(across - 0.12)));
    color = mix(color, bright, lip * 0.9);

    // The surface itself: almost black at its far side, with a little light on the near one.
    let along = clamp((p.y - back) / max(front - back, 0.001), 0.0, 1.0);
    var disc = mix(deep * 0.10, mix(deep, blood, 0.55), along * along);
    let sheen = smoothstep(0.42, 0.0, abs(across - 0.10)) * along * along;
    disc = mix(disc, blood, sheen * 0.55 + beat * 0.10);
    // It climbs the glass a little.
    disc = mix(disc, blood, smoothstep(0.88, 1.0, abs(across)) * 0.35);

    color = mix(color, disc, top / max(body + top, 0.001));
    let shown = clamp(body + top, 0.0, 1.0) * inside;
    return rune_from_srgb(vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), shown));
}
