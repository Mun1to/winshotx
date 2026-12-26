// fxc /T vs_5_0 /E vertices /Fo hdr_vs.cso hdr.hlsl
// fxc /T ps_5_0 /E convertir /Fo hdr_ps.cso hdr.hlsl
Texture2D<float4> origen : register(t0);
cbuffer Pantalla : register(b0) {
    float blanco;
    uint2 esquina;
};

// Un triangulo que cubre el recorte entero sin un buffer de vertices.
float4 vertices(uint id : SV_VertexID) : SV_Position {
    return float4(id == 2 ? 3 : -1, id == 1 ? 3 : -1, 0, 1);
}

float4 convertir(float4 posicion : SV_Position) : SV_Target {
    float4 pixel = origen.Load(int3(uint2(posicion.xy) + esquina, 0));
    // En scRGB 1 equivale a 80 nits. El blanco SDR lo elige el usuario por pantalla.
    // Para luces por encima de ese blanco, conservar el tono en vez de cortar cada canal.
    float pico = max(pixel.r, max(pixel.g, pixel.b));
    float3 rgb = saturate(pixel.rgb / max(blanco, pico));
    float3 srgb = rgb <= 0.0031308 ? 12.92 * rgb : 1.055 * pow(rgb, 1.0 / 2.4) - 0.055;
    return float4(srgb, pixel.a);
}
