// SPDX-License-Identifier: AGPL-3.0-or-later
#include <png.h>
#include <jpeglib.h>
#include <setjmp.h>
struct jpeg_guard {
    struct jpeg_error_mgr mgr;
    jmp_buf jump;
};
static void jpeg_failure(j_common_ptr p)
{
    longjmp(((struct jpeg_guard*)p->err)->jump, 1);
}
int encode(int fd, unsigned char*rgb, int w, int h, int jpg)
{
    int dupfd = dup(fd);
    if (dupfd < 0)
        return 0;
    FILE*f = fdopen(dupfd, "wb");
    if (!f) {
        close(dupfd);
        return 0;
    }
    int ok = 0;
    if (jpg) {
        struct jpeg_compress_struct c = {0};
        struct jpeg_guard guard;
        c.err = jpeg_std_error(&guard.mgr);
        guard.mgr.error_exit = jpeg_failure;
        if (setjmp(guard.jump)) {
            jpeg_destroy_compress(&c);
            fclose(f);
            return 0;
        }
        jpeg_create_compress(&c);
        jpeg_stdio_dest(&c, f);
        c.image_width = w;
        c.image_height = h;
        c.input_components = 3;
        c.in_color_space = JCS_RGB;
        jpeg_set_defaults(&c);
        jpeg_set_quality(&c, 92, TRUE);
        jpeg_start_compress(&c, TRUE);
        while (c.next_scanline < h) {
            JSAMPROW row = rgb + 3 * w * c.next_scanline;
            jpeg_write_scanlines(&c, &row, 1);
        }
        jpeg_finish_compress(&c);
        jpeg_destroy_compress(&c);
        ok = 1;
    } else {
        png_image im = {.version = PNG_IMAGE_VERSION, .width = w, .height = h, .format = PNG_FORMAT_RGB};
        ok = png_image_write_to_stdio(&im, f, 0, rgb, 0, NULL);
        png_image_free(&im);
    }
    return fclose(f) == 0 && ok;
}
#include <openjpeg-2.5/openjpeg.h>
#include <tiffio.h>
#include <sys/syscall.h>
static int ramfd(void)
{
    return syscall(SYS_memfd_create, "nitro", 1);
}
static void release_codec(void**lib)
{
    if (*lib)
        dlclose(*lib);
}
#define BIND(f) __typeof__(&f) p_##f=dlsym(lib,#f);if(!p_##f)return 0;
int jpx(unsigned char*src, size_t len, unsigned char*out, unsigned w, unsigned h)
{
    void*lib __attribute__((cleanup(release_codec))) = dlopen("libopenjp2.so.7", RTLD_NOW | RTLD_LOCAL);
    if (!lib)
        return 0;
    BIND(opj_create_decompress)
    BIND(opj_decode)
    BIND(opj_destroy_codec)
    BIND(opj_end_decompress)
    BIND(opj_image_destroy)
    BIND(opj_read_header)
    BIND(opj_set_default_decoder_parameters)
    BIND(opj_setup_decoder)
    BIND(opj_stream_create_default_file_stream)
    BIND(opj_stream_destroy)

    int fd = ramfd();
    if (fd < 0)
        return 0;
    if (len < 4 || write(fd, src, len) != (ssize_t)len) {
        close(fd);
        return 0;
    }
    char path[64];
    snprintf(path, sizeof(path), "/proc/self/fd/%d", fd);
    opj_stream_t*s = p_opj_stream_create_default_file_stream(path, OPJ_TRUE);
    close(fd);
    if (!s)
        return 0;
    opj_codec_t*c = p_opj_create_decompress(src[0] == 255 ? OPJ_CODEC_J2K : OPJ_CODEC_JP2);
    opj_dparameters_t p;
    p_opj_set_default_decoder_parameters(&p);
    opj_image_t*i = NULL;
    int ok = 0;
    if (!c || !p_opj_setup_decoder(c, &p) || !p_opj_read_header(s, c, &i) || !i || (i->numcomps != 3 && i->numcomps != 1))
        goto done;
    for (int k = 0; k < i->numcomps; k++) {
        opj_image_comp_t a = i->comps[k];
        if (a.w != w || a.h != h || a.prec != 8 || a.sgnd)
            goto done;
    }
    if (!p_opj_decode(c, s, i) || !p_opj_end_decompress(c, s))
        goto done;
    for (size_t j = 0; j < w * h; j++)
        for (int k = 0; k < 3; k++)
            *out++ = i->comps[i->numcomps == 1 ? 0 : k].data[j];
    ok = 1;
done:
    if (i)
        p_opj_image_destroy(i);
    if (c)
        p_opj_destroy_codec(c);
    p_opj_stream_destroy(s);
    return ok;
}
int fax(unsigned char*src, size_t len, unsigned char*out, unsigned w, unsigned h, int k, int align, int eol)
{
    void*lib __attribute__((cleanup(release_codec))) = dlopen("libtiff.so.6", RTLD_NOW | RTLD_LOCAL);
    if (!lib)
        return 0;
    BIND(TIFFCleanup)
    BIND(TIFFClose)
    BIND(TIFFFdOpen)
    BIND(TIFFReadEncodedStrip)
    BIND(TIFFSetField)
    BIND(TIFFWriteDirectory)
    BIND(TIFFWriteRawStrip)

    int fd = ramfd();
    if (fd < 0)
        return 0;
    TIFF*t = p_TIFFFdOpen(fd, "nitro", "w");
    if (!t) {
        close(fd);
        return 0;
    }
    int type = k < 0 ? COMPRESSION_CCITTFAX4 : (k == 0 && !eol ? COMPRESSION_CCITTRLE : COMPRESSION_CCITTFAX3);
    p_TIFFSetField(t, TIFFTAG_IMAGEWIDTH, w);
    p_TIFFSetField(t, TIFFTAG_IMAGELENGTH, h);
    p_TIFFSetField(t, TIFFTAG_ROWSPERSTRIP, h);
    p_TIFFSetField(t, TIFFTAG_BITSPERSAMPLE, 1);
    p_TIFFSetField(t, TIFFTAG_PHOTOMETRIC, PHOTOMETRIC_MINISWHITE);
    p_TIFFSetField(t, TIFFTAG_COMPRESSION, type);
    if (type == COMPRESSION_CCITTFAX3)
        p_TIFFSetField(t, TIFFTAG_GROUP3OPTIONS, (k > 0 ? GROUP3OPT_2DENCODING : 0) | (align ? GROUP3OPT_FILLBITS : 0));
    int ok = p_TIFFWriteRawStrip(t, 0, src, len) == len && p_TIFFWriteDirectory(t);
    p_TIFFCleanup(t);
    if (!ok || lseek(fd, 0, SEEK_SET) < 0) {
        close(fd);
        return 0;
    }
    t = p_TIFFFdOpen(fd, "nitro", "r");
    if (!t) {
        close(fd);
        return 0;
    }
    size_t size = ((w + 7) / 8) * h;
    ok = p_TIFFReadEncodedStrip(t, 0, out, size) == size;
    p_TIFFClose(t);
    return ok;
}
int fast_jpeg(unsigned char*src, size_t len, unsigned char*out, unsigned w, unsigned h, unsigned channels, unsigned eighths)
{
    struct jpeg_decompress_struct c = {0};
    struct jpeg_guard guard;
    c.err = jpeg_std_error(&guard.mgr);
    guard.mgr.error_exit = jpeg_failure;
    if (setjmp(guard.jump)) {
        jpeg_destroy_decompress(&c);
        return 0;
    }
    jpeg_create_decompress(&c);
    jpeg_mem_src(&c, src, len);
    int ok = 0;
    if (jpeg_read_header(&c, TRUE) != JPEG_HEADER_OK || c.image_width != w || c.image_height != h || c.num_components != channels)
        goto done_jpeg;
    c.scale_num = eighths;
    c.scale_denom = 8;
    c.out_color_space = channels == 1 ? JCS_GRAYSCALE : JCS_RGB;
    if (!jpeg_start_decompress(&c) || c.output_components != channels || c.output_width != (w * eighths + 7) / 8 || c.output_height != (h * eighths + 7) / 8)
        goto done_jpeg;
    while (c.output_scanline < c.output_height) {
        JSAMPROW row = out + (size_t)c.output_scanline * c.output_width * channels;
        if (jpeg_read_scanlines(&c, &row, 1) != 1)
            goto done_jpeg;
    }
    ok = jpeg_finish_decompress(&c);
done_jpeg:
    jpeg_destroy_decompress(&c);
    return ok;
}
