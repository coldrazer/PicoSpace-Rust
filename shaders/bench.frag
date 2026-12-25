#version 450
layout(std140,binding=1) uniform Scene {
    mat4 vp;
    vec4 eye;
    vec4 rotation;
    vec4 model;
    vec4 surface; // metallic, roughness, opacity, studio exposure
} s;
layout(binding=0) uniform sampler2D atlas;
layout(location=0) in vec3 coord;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 uv;
layout(location=3) flat in int kind;
layout(location=0) out vec4 color;
const float PI=3.14159265;

vec3 room(vec3 ray){
    float fog=exp(-abs(ray.y)*5.0);
    vec3 sky=vec3(0.004,0.009,0.025)+vec3(0.025,0.07,0.13)*fog;
    sky+=vec3(0.01,0.025,0.045)*max(ray.y,0.);
    float t=(s.eye.y+0.68)/max(-ray.y,0.001);
    vec2 p=s.eye.xz+ray.xz*t;
    vec2 cell=p*2.0;
    vec2 grid=abs(fract(cell-0.5)-0.5)/max(fwidth(cell),vec2(0.0001));
    float lines=1.0-smoothstep(0.0,1.2,min(grid.x,grid.y));
    float fade=exp(-0.18*length(p))*smoothstep(0.02,0.16,-ray.y);
    sky+=fade*vec3(0.026,0.09,0.15)*lines;
    return sky;
}

// Mip strip with a square-root encoding of the linear studio radiance.
vec3 sampleLevel(vec2 env,float level){
    float w=512.0*exp2(-level);
    vec2 texel=vec2(1024.-2.*w,512.)+0.5+env*(vec2(w,0.5*w)-1.);
    vec3 c=textureLod(atlas,texel/vec2(1024,768),0).rgb;
    return c*c*16.;
}
vec3 envMap(vec3 dir,float lod){
    float az=abs(dir.x)+abs(dir.z)>1e-6?atan(dir.z,dir.x):0.0;
    vec2 env=vec2(0.5+az/(2.*PI),acos(clamp(dir.y,-1.,1.))/PI);
    return mix(sampleLevel(env,floor(lod)),sampleLevel(env,ceil(lod)),fract(lod))*s.surface.w;
}
vec3 fresnel(vec3 f0,float angle){
    return f0+(1.-f0)*pow(1.-clamp(angle,0.,1.),5.);
}
vec3 light(vec3 n,vec3 v,vec3 l,vec3 radiance,vec3 base,vec3 f0,float rough){
    vec3 h=normalize(v+l);
    float nl=max(dot(n,l),0.), nv=max(dot(n,v),0.001), nh=max(dot(n,h),0.);
    float a2=rough*rough*rough*rough;
    float q=nh*nh*(a2-1.)+1.;
    float D=a2/max(PI*q*q,1e-7);
    float k=(rough+1.)*(rough+1.)/8.;
    float G=(nv/(nv*(1.-k)+k))*(nl/(nl*(1.-k)+k));
    vec3 F=fresnel(f0,dot(h,v));
    vec3 diffuse=(1.-F)*(1.-s.surface.x)*base/PI;
    return (diffuse+D*G*F/max(4.*nv*nl,0.001))*radiance*nl;
}
vec4 specimen(){
    int id=int(s.model.z);
    vec3 v=normalize(s.eye.xyz-coord);
    vec3 n=normalize(normal);
    if (!gl_FrontFacing) n=-n;
    float nv=max(dot(n,v),0.);
    if(id==3){
        vec3 bary=vec3(uv,1.-uv.x-uv.y);
        vec3 a=smoothstep(vec3(0),max(fwidth(bary)*1.4,vec3(0.00001)),bary);
        float edge=1.-min(a.x,min(a.y,a.z));
        if(edge<0.01)discard;
        return vec4(0.05,0.91,0.62,edge*s.surface.z);
    }
    if(id==2){
        float stripe=0.12*sin(coord.y/s.model.x*240.);
        return vec4(vec3(0.028,0.65,1.)*(0.45+pow(1.-nv,2.)+stripe),s.surface.z);
    }
    vec3 base=id==0?vec3(0.68,0.79,0.94):id==1?vec3(0.03,0.52,0.91):vec3(0.95,0.32,0.025);
    float rough=max(0.045,s.surface.y);
    vec3 f0=mix(vec3(0.04),base,s.surface.x);
    vec3 c=light(n,v,normalize(vec3(-0.48,0.8,0.52)),vec3(2.7,2.9,3.4),base,f0,rough)
          +light(n,v,normalize(vec3(0.75,0.26,-0.5)),vec3(0.65,1.7,2.5),base,f0,rough);
    vec3 F=fresnel(f0,nv);
    vec3 r=reflect(-v,n);
    c+=envMap(r,rough*6.7)*F*(1.-0.56*rough);
    c+=base*(1.-s.surface.x)*(0.045+envMap(n,6.2)*0.23)*(1.-F);
    float alpha=s.surface.z;
    if(id==1){
        c+=envMap(refract(-v,n,0.66),rough*5.)*base*0.44;
        alpha=mix(alpha,1.,pow(1.-nv,3.));
    }
    return vec4(c/(1.+c),alpha);
}
void main(){
    if(kind==0) color=vec4(room(normalize(coord)),1.);
    else if(kind==1) color=specimen();
    else{
        float a=1.;
        if(kind==3){
            vec2 stepUV=0.24*fwidth(uv);
            vec2 p=vec2(stepUV.x,-stepUV.y);
            vec2 scale=vec2(1./1024.,1./768.);
            a=texture(atlas,(uv+stepUV)*scale).r+texture(atlas,(uv-stepUV)*scale).r+
              texture(atlas,(uv+p)*scale).r+texture(atlas,(uv-p)*scale).r;
            a=clamp(a*0.35,0.,1.);
        }
        color=vec4(pow(normal,vec3(2.2)),a);
    }
    if(s.eye.w>0.5) color.rgb=pow(max(color.rgb,vec3(0)),vec3(1./2.2));
}
