#include <stddef.h>
/* N=1, NCHW, dilation 1. Explicit grouped geometry from the pinned graphs. */
void conv(const float *x,const float *w,const float *bias,float *y,const int *d) {
    int ci=d[0], hi=d[1], wi=d[2], co=d[3], kh=d[4], kw=d[5], g=d[6];
    int sy=d[7], sx=d[8], py=d[9], px=d[10], ho=d[11], wo=d[12], trans=d[13];
    int cg=ci/g, og=co/g;
    if (!trans && kh==1 && kw==1 && sy==1 && sx==1 &&
        py==0 && px==0 && ho==hi && wo==wi) {
        size_t plane=(size_t)hi*wi;
        for (int o=0;o<co;++o) {
            float *out=y+(size_t)o*plane;
            for (size_t j=0;j<plane;++j) out[j]=bias[o];
            for (int k=0;k<cg;++k) {
                float weight=w[o*cg+k];
                const float *in=x+((size_t)(o/og)*cg+k)*plane;
                for (size_t j=0;j<plane;++j) out[j]+=weight*in[j];
            }
        }
        return;
    }

    if (!trans && sx==1) {
        size_t in_plane=(size_t)hi*wi, out_plane=(size_t)ho*wo;
        for (int o=0;o<co;++o) {
            float *out=y+(size_t)o*out_plane;

            for (size_t j=0;j<out_plane;++j) out[j]=bias[o];
            // Accumulate adjacent outputs together in the same c,i,j order
            // as the scalar kernel, including grouped decoder convolutions.
            for (int c=0;c<cg;++c) {
                const float *in=x+((size_t)(o/og)*cg+c)*in_plane;
                for (int a=0;a<ho;++a)
                for (int i=0;i<kh;++i) {
                    int h=a*sy-py+i;
                    if (h<0 || h>=hi) continue;
                    for (int j=0;j<kw;++j) {
                        int begin=px-j>0?px-j:0;
                        int limit=wi+px-j<wo?wi+px-j:wo;
                        float weight=w[((o*cg+c)*kh+i)*kw+j];
                        for (int b=begin;b<limit;++b)
                            out[a*wo+b]+=weight*in[h*wi+b-px+j];
                    }
                }
            }
        }
        return;
    }
    for (int o=0;o<co;++o)
        for (int a=0;a<ho;++a)
            for (int b=0;b<wo;++b) {
                float sum=bias[o];
                for(int c=0;c<cg;++c)
                    for(int i=0;i<kh;++i)
                        for(int j=0;j<kw;++j) {
                            int h=trans?a+py-i:a*sy-py+i;
                            int v=trans?b+px-j:b*sx-px+j;
                            if(trans) {
                                if(h<0||v<0||h%sy||v%sx) continue;
                                h/=sy; v/=sx;
                            }
                            if(h<0||h>=hi||v<0||v>=wi) continue;
                            int ic=o/og*cg+c;
                            int wi0=trans?ic*og+o%og:o*cg+c;
                            sum+=x[(ic*hi+h)*wi+v]*w[(wi0*kh+i)*kw+j];
                        }
                y[(o*ho+a)*wo+b]=sum;
            }
}
