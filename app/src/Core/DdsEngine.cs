using System;
using System.Collections.Generic;
using System.Linq;

namespace ShrinkerV.Core
{
    internal static class DdsEngine
    {
        private const int DDS_MAGIC = 0x20534444;
        private const int FCC_DX10  = 0x30315844; // "DX10"

        public enum DdsFmt { Unknown, Bc1, Bc2, Bc3, Bc4, Bc5, Bc7, Rgba8 }

        public struct DdsHeader
        {
            public int Width, Height, MipCount;
            public DdsFmt Format;
            public string FormatName;    // human-readable name for skip logging
            public int DataOffset;       // 128 for classic, 148 for DX10
        }

        public static DdsHeader ParseHeader(byte[] dds)
        {
            var h = new DdsHeader { FormatName = "Unknown", DataOffset = 128 };
            if (dds == null || dds.Length < 128) return h;
            if (BitConverter.ToInt32(dds, 0) != DDS_MAGIC) return h;
            h.Height   = BitConverter.ToInt32(dds, 12);
            h.Width    = BitConverter.ToInt32(dds, 16);
            h.MipCount = BitConverter.ToInt32(dds, 28);
            if (h.MipCount == 0) h.MipCount = 1;
            int pfFlags = BitConverter.ToInt32(dds, 80);
            int fourcc  = BitConverter.ToInt32(dds, 84);
            int rgbBits = BitConverter.ToInt32(dds, 88);

            const int FCC_DXT1 = 0x31545844;
            const int FCC_DXT2 = 0x32545844; // DXT2 (BC2 premultiplied alpha)
            const int FCC_DXT3 = 0x33545844; // DXT3 (BC2)
            const int FCC_DXT5 = 0x35545844;
            const int FCC_ATI1 = 0x31495441;
            const int FCC_ATI2 = 0x32495441;
            const int FCC_BC5U = 0x55354342;
            const int FCC_BC5S = 0x53354342;

            if ((pfFlags & 4) != 0)
            {
                if (fourcc == FCC_DX10 && dds.Length >= 148)
                {
                    // DX10 extended header at offset 128
                    int dxgiFmt = BitConverter.ToInt32(dds, 128);
                    h.DataOffset = 148;
                    h.Format     = DxgiToFmt(dxgiFmt, out h.FormatName);
                }
                else if (fourcc == FCC_DXT1) { h.Format = DdsFmt.Bc1;  h.FormatName = "BC1/DXT1"; }
                else if (fourcc == FCC_DXT2 || fourcc == FCC_DXT3) { h.Format = DdsFmt.Bc2;  h.FormatName = "BC2/DXT2-3"; }
                else if (fourcc == FCC_DXT5) { h.Format = DdsFmt.Bc3;  h.FormatName = "BC3/DXT5"; }
                else if (fourcc == FCC_ATI1) { h.Format = DdsFmt.Bc4;  h.FormatName = "BC4/ATI1"; }
                else if (fourcc == FCC_ATI2 || fourcc == FCC_BC5U || fourcc == FCC_BC5S)
                                             { h.Format = DdsFmt.Bc5;  h.FormatName = "BC5/ATI2"; }
                else
                {
                    h.Format = DdsFmt.Unknown;
                    h.FormatName = "FCC_" + ((char)(fourcc & 0xFF)).ToString()
                                          + ((char)((fourcc >> 8) & 0xFF)).ToString()
                                          + ((char)((fourcc >> 16) & 0xFF)).ToString()
                                          + ((char)((fourcc >> 24) & 0xFF)).ToString();
                }
            }
            else if ((pfFlags & 0x40) != 0 && rgbBits == 32) { h.Format = DdsFmt.Rgba8; h.FormatName = "RGBA8"; }
            else if ((pfFlags & 0x40) != 0 && rgbBits == 24) { h.Format = DdsFmt.Unknown; h.FormatName = "RGB24"; }
            else if ((pfFlags & 0x40) != 0 && rgbBits == 16) { h.Format = DdsFmt.Unknown; h.FormatName = "RGB16"; }
            else if ((pfFlags & 0x20000) != 0 && rgbBits == 8) { h.Format = DdsFmt.Unknown; h.FormatName = "L8"; }
            else if ((pfFlags & 1) != 0 && rgbBits == 8) { h.Format = DdsFmt.Unknown; h.FormatName = "A8"; }
            else if (rgbBits > 0)
            {
                h.Format = DdsFmt.Unknown;
                h.FormatName = "Unknown" + rgbBits + "bit";
            }
            return h;
        }

        private static DdsFmt DxgiToFmt(int dxgi, out string name)
        {
            switch (dxgi)
            {
                case 71: case 72: name = "BC1/DX10";  return DdsFmt.Bc1;
                case 74: case 75: name = "BC2/DX10";  return DdsFmt.Bc2; // BC2→treat as BC3
                case 77: case 78: name = "BC3/DX10";  return DdsFmt.Bc3;
                case 80: case 81: name = "BC4/DX10";  return DdsFmt.Bc4;
                case 83: case 84: name = "BC5/DX10";  return DdsFmt.Bc5;
                case 95: case 96: name = "BC6H/DX10"; return DdsFmt.Unknown; // HDR — skip
                case 98: case 99: name = "BC7/DX10";  return DdsFmt.Bc7;
                case 28: name = "RGBA8/DX10";          return DdsFmt.Rgba8;
                case 87: name = "BGRA8/DX10";          return DdsFmt.Rgba8; // will swap channels
                default: name = "DXGI_" + dxgi;        return DdsFmt.Unknown;
            }
        }

        // ── DECOMPRESS ────────────────────────────────────────────────────────────
        public static int BytesPerBlock(DdsFmt f)
        { return (f == DdsFmt.Bc1 || f == DdsFmt.Bc4) ? 8 : 16; }

        // Размер одного mip-уровня в байтах.
        private static long MipByteSize(int w, int h, DdsFmt fmt)
        {
            if (fmt == DdsFmt.Rgba8) return (long)w * h * 4;
            return Math.Max(1L, (w + 3L) / 4) * Math.Max(1L, (h + 3L) / 4) * BytesPerBlock(fmt);
        }

        // ── ВЫБОР ИСХОДНОГО MIP ───────────────────────────────────────────────────
        // Ключевая оптимизация: нет смысла декодить mip 0 (2048x2048) и потом
        // ресайзить до 512x512, если в DDS уже лежит готовый mip 2 = 512x512.
        // Находим наименьший mip, который >= целевого размера, и декодим ЕГО.
        // Экономия до 16x работы декодера на крупных текстурах.
        internal static bool ContainsMipChain(long available, int width, int height, int levels, DdsFmt format)
        {
            for (int level = 0; level < levels; level++)
            {
                available -= MipByteSize(width, height, format);
                if (available < 0) return false;
                width = Math.Max(1, width / 2);
                height = Math.Max(1, height / 2);
            }
            return true;
        }

        public struct MipPick { public int Offset, Width, Height; }

        [System.Runtime.InteropServices.DllImport("Shrinker V by akiooo.exe", CallingConvention=System.Runtime.InteropServices.CallingConvention.Cdecl)]
        private static extern unsafe int shrink_mips(byte* src,uint length,uint format,uint sw,uint sh,uint w,uint h,int gray,byte* dst,uint capacity);

        internal static byte[] Transform(byte[] dds, MipPick pick, DdsFmt format,
            int width, int height, bool grayscale, out int levels)
        {
            if (width < 1 || height < 1 || pick.Width < width || pick.Height < height ||
                pick.Width > ushort.MaxValue || pick.Height > ushort.MaxValue)
                throw new ArgumentOutOfRangeException("pick");
            long bytes = MipByteSize(pick.Width, pick.Height, format);

            if (pick.Offset < 0 || bytes > dds.Length - (long)pick.Offset ||
                (long)pick.Width * pick.Height * 4 > int.MaxValue)
                throw new ArgumentException("Invalid or truncated source mip.");
            long length = 0;
            for (int w = width, h = height; ; w = Math.Max(4,w/2), h = Math.Max(4,h/2)) {
                length += MipByteSize(w,h,format);
                if (w <= 4 || h <= 4) break;
            }
            var output = new byte[checked((int)length)];
            unsafe {
                fixed (byte* src = &dds[pick.Offset], dst = output)
                    levels = shrink_mips(src, (uint)(dds.Length-pick.Offset), (uint)format,
                        (uint)pick.Width, (uint)pick.Height, (uint)width, (uint)height,
                        grayscale ? 1 : 0, dst, (uint)output.Length);
            }
            if (levels < 1) throw new ArgumentException("Invalid encoded mip chain.");
            return output;
        }

        public static MipPick PickSourceMip(byte[] dds, DdsHeader hdr, int targetW, int targetH)
        {
            var pick = new MipPick
            {
                Offset = hdr.DataOffset,
                Width  = hdr.Width,
                Height = hdr.Height
            };
            int levels = hdr.MipCount > 0 ? hdr.MipCount : 1;
            if (levels <= 1) return pick;

            int off = pick.Offset, w = hdr.Width, h = hdr.Height;
            for (int lvl = 0; lvl < levels; lvl++)
            {
                long sz = MipByteSize(w, h, hdr.Format);
                // Данных на этот уровень не хватает — дальше идти нельзя
                if (sz > dds.Length - off) break;

                // Этот уровень ещё покрывает цель — запоминаем как лучший
                if (w >= targetW && h >= targetH)
                { pick.Offset = off; pick.Width = w; pick.Height = h; }
                else break; // уже мельче цели — предыдущий был оптимальным

                if (w <= 4 || h <= 4) break;
                off += (int)sz;
                w = Math.Max(1, w / 2);
                h = Math.Max(1, h / 2);
            }
            return pick;
        }

    }
}
