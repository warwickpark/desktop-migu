// Frame coordinates are in device pixels, drawing coordinates are in model units.
// Colors stay in the illustrator's sRGB palette until the final composition pass.
struct Sheet {
    center: vec4<f32>, // object x,y and window pixels x,y
    size: vec4<f32>,   // backing pixels per metre, tile span, line radius, boiling phase
    face: vec4<f32>,   // expression, gaze or curl angle, cheek blush, mouth or tear amount
    hair: vec4<f32>,   // forelock lift, bind-space crease height, voice envelope, tile edge
    motion: vec4<f32>, // in-between rotation (cos, sin) and the two eyelids
    paper: vec4<f32>,  // white stage or transparent icon backing
};
@group(0) @binding(0) var<uniform> frame: Sheet;
@group(0) @binding(1) var cloth: sampler;
@group(0) @binding(2) var faceprint: texture_2d<f32>;
@group(0) @binding(3) var fabric_print: texture_2d<f32>;
@group(1) @binding(0) var paint: texture_2d<f32>;
@group(1) @binding(1) var labels: texture_2d<f32>;

const ink=vec3(0.246,0.196,0.203);
const skin=vec3(1.,0.947,0.928);
// Colours and line width sampled from the supplied 1536px face-print.
const lip_ink=vec3(215.,109.,134.)/255.;
const lip_fill=vec3(255.,181.,192.)/255.;
const lip_width=9.;
struct Panel {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) contour: vec3<f32>,
    @location(2) @interpolate(flat) id: u32,
    @location(3) @interpolate(flat) mat: u32,
    @location(4) print_uv: vec2<f32>,
    @location(5) @interpolate(flat) print_style: vec2<u32>
};

@vertex fn figure(@location(0) point:vec3<f32>, @location(1) uv:vec2<f32>,
    @location(2) contour:vec3<f32>, @location(3) id:u32, @location(4) mat:u32,
    @location(5) print_uv:vec2<f32>, @location(6) print_style:vec2<u32>) -> Panel {
    var v: Panel;
    v.pos=vec4((point.xy-frame.center.xy)*2./frame.size.y,0.5-point.z*0.14,1.);
    if id==1u || id==2u {
        v.pos.z-=contour.z;
    }
    v.uv=uv;
    v.print_uv=print_uv;
    v.print_style=print_style;
    v.contour=contour;
    v.id=id;
    v.mat=mat;
    return v;
}

fn mark(d:f32)->f32 {return 1.-smoothstep(-0.002,0.002,d);}
// Draw eyelids in the same projected units as the fabric outlines. Project
// the stroke centreline through the local UV tangent frame before inking it.
// The outline radius is independent of eye size, camera yaw and foreshortening.
fn eyelid(p:vec2<f32>,mode:u32,axes:mat2x2<f32>,tile:vec2<f32>)->f32 {
    if abs(p.x)>0.108 || abs(p.y)>0.13 {return 0.;}
    let origin=vec2(0.);
    var dist=1000.;
    if mode==7u {
        let tip=axes*(p-vec2(-0.040,0.));
        let hi=axes*(p-vec2(0.046,-0.040));
        let lo=axes*(p-vec2(0.046,0.040));
        dist=min(line(origin,tip,hi),line(origin,tip,lo));
    } else if mode==8u {
        // A single loose curl. Leave daylight around the inner end even
        // when the head is small enough for the stroke to be a few pixels.
        let curl=array(
            vec2(0.006,-0.069),
            vec2(-0.070,-0.071),vec2(-0.070,0.004),
            vec2(-0.076,0.068),vec2(0.005,0.066),
            vec2(0.075,0.064),vec2(0.066,-0.001),
            vec2(0.063,-0.044),vec2(0.011,-0.032),
            vec2(-0.032,-0.024),vec2(-0.029,0.004),
            vec2(-0.024,0.033),vec2(0.008,0.025),
            vec2(0.023,0.021),vec2(0.024,0.005));
        for(var i=0u;i<14u;i+=2u){
            dist=min(dist,pen(origin,axes*(p-curl[i]),axes*(p-curl[i+1u]),axes*(p-curl[i+2u])));
        }
    } else {
        let bend=select(1.,-1.,mode==5u);
        let y=0.008+0.010*bend;
        dist=pen(origin,axes*(p-vec2(-0.054,y)),axes*(p-vec2(0.,y-0.042*bend)),axes*(p-vec2(0.054,y)));
    }
    let radius=ink_radius(tile)*frame.hair.w/frame.size.y;
    return 1.-smoothstep(radius-0.58,radius+0.58,dist);
}
// Measure the distance after moving the vertices. Even on the widest
// vowel all the mouths use the original nine-texel embroidery.
fn mouth_print(base:vec3<f32>,p:vec2<f32>,mode:u32,voice:f32,aa:f32)->vec3<f32>{
    if mode==5u || abs(p.x)>78. || abs(p.y)>84. {return base;}
    var dist=0.;
    var open=true;
    var fill=1.;
    var coverage=1.;
    if mode==0u || mode==1u || mode==3u || mode==9u {
        // The angry mouth is the same triangle turned upside down. At rest
        // only its two sloping sides are visible, each one stitch wide.
        let angry=mode==3u;
        let q=select(p,-p-vec2(0.,2.),angry);
        let w=select(27.+8.*voice,54.-10.*voice,angry);
        let h=select(23.+16.*voice,28.+14.*voice,angry);
        let side=dot(vec2(abs(q.x),q.y-h),normalize(vec2(2.*h,w)));
        dist=max(-q.y-h,side);
        if angry {
            let chevron=smoothstep(-aa,aa,side+lip_width);
            coverage=mix(chevron,1.,smoothstep(0.015,0.16,voice));
        }
        if mode==9u {
            // Morph one outline, so the smile closes before the lip quivers.
            let wet=frame.face.w;
            let quiver=2.+9.*wet;
            let lip=pen(p,vec2(-17.,quiver*0.28),vec2(0.,-quiver),vec2(17.,quiver*0.28))-lip_width*0.42;
            fill=1.-smoothstep(0.,0.58,wet);
            dist=mix(lip,dist,fill);
        }
    } else if mode==2u || mode==4u {
        open=false;
        let arch=select(0.,17.,mode==4u);
        let w=select(31.,38.,mode==4u);
        dist=pen(p,vec2(-w,arch*0.5),vec2(0.,-arch*1.5),vec2(w,arch*0.5))-lip_width*0.5;
    } else {
        let r=vec2(24.+4.*voice,22.+17.*max(frame.face.w,voice));
        let q=length(p/r);
        dist=(q-1.)*q/max(0.00001,length(p/(r*r)));
        if q<0.01 {dist=-r.x;}
    }
    let color=select(lip_ink,mix(lip_ink,lip_fill,fill*(1.-smoothstep(-aa,aa,dist+lip_width))),open);
    return mix(base,color,coverage*(1.-smoothstep(-aa,aa,dist)));
}
fn expression(uv:vec2<f32>,tile:vec2<f32>)->vec3<f32>{
    let dx=dpdx(uv);
    let dy=dpdy(uv);
    let det=dx.x*dy.y-dx.y*dy.x;

    let mode=u32(frame.face.x);
    let voice=frame.hair.z;
    // One pair of anchors for the printed eyes, lids, curls and tears.
    // The second face channel carries the curl angle when dizzy.
    let gaze=select(frame.face.y*0.018,0.,mode==8u);
    let eye=uv-vec2(0.5+gaze,0.632);
    let p=vec2(abs(eye.x)-0.160,eye.y);
    let d=vec2(abs(uv.x-0.5)-0.235,uv.y-0.723);
    let cheek=exp(-dot(d/vec2(0.088,0.055),d/vec2(0.088,0.055)));
    var c=mix(skin,vec3(1.,0.607,0.686),cheek*(0.38+0.38*frame.face.z));
    let inv=select(0.,1./det,abs(det)>0.0000000001);
    let axes=mat2x2<f32>(vec2(dy.y,-dx.y),vec2(-dy.x,dx.x))*inv;
    // Blink only the dark embroidered oval. The blush, mouth and the
    // surrounding fabric stay in their undistorted UV coordinates.
    if (mode==0u || mode==9u) && abs(uv.x-0.5)>0.076 {
        let w=clamp(select(frame.motion.w,frame.motion.z,uv.x>0.5),0.,1.);
        // Sample the original embroidery around its fixed eye centres.
        // Blink by masking this fixed print from above and below.
        let local=p/vec2(1.18,1.035);
        let source=uv-vec2(gaze,0.);
        // The resting embroidery is already sized and positioned in the GLB.
        let original=textureSampleLevel(faceprint,cloth,source,0.).r;
        let print=clamp((1.-original)/(1.-ink.r),0.,1.);
        let edge=mix(0.104,0.0085,w);
        let soft=clamp(0.65*length(vec2(dx.y,dy.y)),0.0004,0.004);
        var lid=abs(local.y);
        var pupil_print=print;
        var shine=0.;
        if mode==9u {
            let wet=frame.face.w;
            // A curved lid follows the oval as it closes over the highlights.
            let u=clamp(local.x/0.053,-1.,1.);
            let arch=0.015*(u*u-0.38)*w;
            lid=abs(local.y-arch)+0.080*u*u*w*(1.-w);
            let pupil=vec2(local.x-0.10*local.y,local.y);
            let oval=mark((length(pupil/vec2(0.047,0.091))-1.)*0.05);
            pupil_print=mix(print,oval,smoothstep(0.,0.60,wet));
            let light=vec2(pupil.x*sign(eye.x),pupil.y+0.045);
            let gleam=mark(length(light+vec2(0.007,0.))-0.013);
            let spark=mark(length(light-vec2(0.011,0.017))-0.006);
            shine=max(gleam,spark)*oval*smoothstep(0.04,0.68,wet);
        }
        let opening=1.-smoothstep(edge-soft,edge+soft,lid);
        c=mix(c,ink,pupil_print*opening);
        c=mix(c,vec3(1.),shine*opening);
    }
    var line=0.;
    if mode==8u {
        // Only the centre differs. Both prints share one curve and phase
        // in face space, including during a turn or a tilted head pose.
        let local=vec2(p.x*sign(eye.x),p.y);
        let a=frame.face.y;
        let turn=mat2x2<f32>(cos(a),-sin(a),sin(a),cos(a));
        line=eyelid(transpose(turn)*local,mode,axes*turn,tile);
    } else if mode==1u || mode==5u || mode==7u {
        let mirrored=mat2x2<f32>(axes[0]*sign(eye.x),axes[1]);
        line=eyelid(p,mode,mirrored,tile);
    } else if mode!=0u && mode!=9u {
        var d=(length(p/vec2(0.053,0.094))-1.)*0.05;
        if mode==2u {d=max(d,-p.y-0.002);}
        if mode==3u {d=max(d,-p.y-0.027-p.x*0.61);}
        if mode==4u {d=length(p/vec2(0.048,0.088))*0.05-0.05;}
        if mode==6u {d=length(p/vec2(0.045,0.075))*0.05-0.05;}
        line=mark(d);
    }
    if mode==6u {c=mix(skin,vec3(1.,0.627,0.695),cheek*0.43);}
    if mode==9u {
        // Tears pool on the lashes a little after the eyes start to shine.
        let wet=frame.face.w;
        let pool=p-vec2(0.043,0.079+0.007*wet);
        let drop=length(pool/vec2(0.025,0.017));
        let tear=mark(0.019*(drop-0.24-0.76*wet))*smoothstep(0.18,0.66,wet);
        let sheen=mix(vec3(1.),vec3(0.78,0.94,0.97),smoothstep(0.002,0.016,pool.y));
        c=mix(c,sheen,tear);
    }
    let aa=clamp(0.60*1536.*max(length(dx),length(dy)),0.8,1.9);
    return mouth_print(mix(c,ink,line),uv*1536.-vec2(768.,1164.),mode,voice,aa);
}
struct GBuffer { @location(0) color:vec4<f32>, @location(1) surface:vec4<f32> };
@fragment fn flats(v:Panel,@builtin(front_facing) outside:bool)->GBuffer{
    let t=v.contour;
    let id=v.id;
    // Only the skirt fabric has a dark lining. The belt and pom-poms
    // share its mesh and must keep their own colours on both sides.
    if (id==11u && v.mat==5u && t.x>0.5) || (id==13u && v.print_style.y==0u && !outside)
        || (id==18u && t.x<0.165 && t.y<0.62) {
        let lining=textureLoad(fabric_print,vec2<i32>(0),0);
        return GBuffer(lining,vec4(25.,0.,0.,1.));
    }
    var c=textureSampleLevel(fabric_print,cloth,v.print_uv,0.).rgb;
    if id==0u {
        if all(frame.face==vec4(0.)) && frame.hair.z==0. && all(frame.motion.zw==vec2(0.)) {
            c=textureSampleLevel(faceprint,cloth,v.print_uv,0.).rgb;
        } else {
            c=expression(v.uv,v.pos.xy);
        }
    }
    // Group touching fabric panels for the outline pass.
    var label=id+1u;
    if id==11u && v.mat==6u {label=23u;}
    if id>=14u && id<=17u {label=15u+(id%2u);}
    if id==18u && t.z>0.21 && t.y<0.575 {label=24u;}
    // Materials marked for a separate outline keep their seam against
    // adjacent panels even when both use the same colour.
    if v.print_style.x!=0u {label=26u+v.mat;}
    var out:GBuffer;
    out.color=vec4(c,1.);
    out.surface=vec4(f32(label),v.pos.z,0.,1.);
    if id==2u {
        // At the crown the ink on each side of the forelock ends independently.
        // Bind coordinates follow every nod and the brushed-up corrective.
        let end=mix(1.375,1.430,smoothstep(-0.066,0.052,t.x));
        let crease=frame.hair.y;
        out.surface.y=mix(end,crease,smoothstep(0.22,0.57,frame.hair.x))-t.y;
    }
    return out;
}

@vertex fn quad(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{
    let p=vec2(f32((i<<1u)&2u),f32(i&2u));
    return vec4(p*2.-1.,0.,1.);
}
@group(2) @binding(0) var seams: texture_2d<f32>;

fn edge(a:vec2<f32>,b:vec2<f32>)->bool {
    if (a.x==2. && b.x==3.) || (a.x==3. && b.x==2.) {
        return select(b.y,a.y,a.x==3.)>0.;
    }
    // The same cloth can overlap itself. Ink the free edge where distant
    // points meet in projection, leaving the shared fold unbroken.
    if a.x==3. && b.x==3. {
        return frame.hair.x>0.5 && a.y*b.y<0. && abs(a.y-b.y)>0.018;
    }
    return a.x!=b.x || (a.x>3. && abs(a.y-b.y)>0.015);
}

// Store a subpixel point on the contour in each occupied 4 x 4 cell. The
// subsequent stroke uses distance to the curve, including its open endpoints.
@fragment fn trace(@builtin(position) pos:vec4<f32>)->@location(0) vec4<f32>{
    let origin=vec2<i32>(pos.xy)*4;
    var sum=vec2(0.);
    var count=0.;
    // Neighbouring texels are shared, so read each one only once.
    var above: array<vec2<f32>,5>;
    for(var x=0;x<5;x++) {above[x]=textureLoad(labels,origin+vec2(x,0),0).xy;}
    for(var y=0;y<4;y++) {
        for(var x=0;x<4;x++) {
            let a=above[x];
            let v=textureLoad(labels,origin+vec2(x,y+1),0).xy;
            let corner=vec2<f32>(f32(x),f32(y));
            if edge(a,above[x+1]) {sum+=corner+vec2(1.,0.5); count+=1.;}
            if edge(a,v) {sum+=corner+vec2(0.5,1.); count+=1.;}
            above[x]=v;
        }
        above[4]=textureLoad(labels,origin+vec2(4,y+1),0).xy;
    }
    return vec4(sum/(4.*max(count,1.)),min(count,1.),1.);
}

fn paper(q:vec2<f32>)->vec4<f32> {
    let a=textureLoad(paint,vec2<i32>(q),0);
    return mix(frame.paper,a,a.a);
}
fn tile_position(pos:vec2<f32>)->vec2<f32>{
    let scale=frame.hair.w/frame.size.y;
    // Window Y points down. This is the inverse of the world-space roll.
    let dir=frame.motion.xy;
    let delta=mat2x2<f32>(dir,vec2(-dir.y,dir.x))*(pos-frame.center.zw);
    return delta*(scale/frame.size.x)+vec2<f32>(frame.hair.w)*0.5;
}
fn ink_radius(p:vec2<f32>)->f32{
    let s=frame.size.w;
    var width=frame.size.z;
    if s>=0. {width*=1.+0.07*sin(p.x*0.061+s)*cos(p.y*0.049-s*2.);}
    return width;
}
fn composite(pos:vec2<f32>)->vec4<f32>{
    let scale=frame.hair.w/frame.size.y;
    let px=scale/frame.size.x;
    let p=tile_position(pos);
    let radius=ink_radius(p)*scale;
    let tile=p*0.25;
    let low=vec2<i32>(floor(tile-(radius+px)*0.25));
    let high=vec2<i32>(floor(tile+(radius+px)*0.25));
    var best=10000.;
    for(var y=low.y;y<=high.y;y++) {
        for(var x=low.x;x<=high.x;x++) {
            let k=vec2(x,y);
            let sample=textureLoad(seams,k,0);
            let delta=(vec2<f32>(k)+sample.xy-tile)*4.;
            best=min(best,select(10000.,dot(delta,delta),sample.z>0.5));
        }
    }
    let aa=max(0.5,0.67*px);
    // Keep the ribbon legible even on a small desktop pet.
    // The outer half of its contour still uses the full silhouette width.
    let label=textureLoad(labels,vec2<i32>(p),0).x;
    let stroke=select(radius,radius*0.42,label==22.);
    let fill=smoothstep(stroke-aa,stroke+aa,sqrt(best));
    let d=px*0.273;
    let surface=(paper(p+vec2(d,d))+paper(p+vec2(-d,d))
          +paper(p+vec2(d,-d))+paper(p-vec2(d,d)))*0.25;
    return mix(vec4(ink,1.),surface,fill);
}
@fragment fn film(@builtin(position) pos:vec4<f32>)->@location(0) vec4<f32>{
    return composite(pos.xy);
}
@fragment fn film_srgb(@builtin(position) pos:vec4<f32>)->@location(0) vec4<f32>{
    let c=composite(pos.xy);
    return vec4(pow((c.rgb+0.055)/1.055,vec3(2.4)),c.a);
}
