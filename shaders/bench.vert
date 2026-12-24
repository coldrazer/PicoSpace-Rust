#version 450
layout(std140,binding=1) uniform Scene {
    mat4 vp;
    vec4 eye;
    vec4 rotation;
    vec4 model; // diameter, depth, material, columns
    vec4 surface;
} s;
layout(location=0) in vec3 pos;
layout(location=1) in vec3 attribute0;
layout(location=2) in vec4 extra;
layout(location=0) out vec3 coord;
layout(location=1) out vec3 normal;
layout(location=2) out vec2 uv;
layout(location=3) flat out int kind;

vec3 rotatePoint(vec3 v) {
    vec4 q=s.rotation;
    return v+2.0*cross(q.xyz,cross(q.xyz,v)+q.w*v);
}
void main(){
    kind=int(extra.z);
    uv=extra.xy;
    normal=attribute0;
    coord=pos;
    if(kind==0){
        vec4 world=inverse(s.vp)*vec4(pos.xy,0.5,1);
        coord=world.xyz/world.w-s.eye.xyz;
        gl_Position=vec4(pos.xy,0.999,1);
    }else if(kind==1){
        float d=s.model.y;
        vec3 center=vec3(0,0.055*d,-d);
        float side=s.model.w;
        if(side>1.0){
            vec2 cell=vec2(mod(float(gl_InstanceIndex),side),floor(float(gl_InstanceIndex)/side));
            center.xy+=((cell+0.5)/side-0.5)*0.65*d;
        }
        float size=side==1.?s.model.x:min(0.43*d,1.7*s.model.x)/side;
        coord=center+rotatePoint(pos)*size;
        normal=rotatePoint(attribute0);
        gl_Position=s.vp*vec4(coord,1);
    }else{
        gl_Position=s.vp*vec4(pos,1);
    }
}
