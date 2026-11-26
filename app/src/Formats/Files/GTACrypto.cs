using System;
using System.Security.Cryptography;

namespace GameFormats.Files
{
	public class GTACrypto
	{
		public static byte[] DecryptAES(byte[] data)
		{
			return DecryptAESData(data, GTA5Keys.PC_AES_KEY);
		}

		public static byte[] EncryptAES(byte[] data)
		{
			return EncryptAESData(data, GTA5Keys.PC_AES_KEY);
		}

		public static byte[] DecryptAESData(byte[] data, byte[] key, int rounds = 1)
		{
			Rijndael rijndael = Rijndael.Create();
			rijndael.KeySize = 256;
			rijndael.Key = key;
			rijndael.BlockSize = 128;
			rijndael.Mode = CipherMode.ECB;
			rijndael.Padding = PaddingMode.None;
			byte[] array = (byte[])data.Clone();
			int num = data.Length - data.Length % 16;
			if (num > 0)
			{
				ICryptoTransform cryptoTransform = rijndael.CreateDecryptor();
				for (int i = 0; i < rounds; i++)
				{
					cryptoTransform.TransformBlock(array, 0, num, array, 0);
				}
			}
			return array;
		}

		public static byte[] EncryptAESData(byte[] data, byte[] key, int rounds = 1)
		{
			Rijndael rijndael = Rijndael.Create();
			rijndael.KeySize = 256;
			rijndael.Key = key;
			rijndael.BlockSize = 128;
			rijndael.Mode = CipherMode.ECB;
			rijndael.Padding = PaddingMode.None;
			byte[] array = (byte[])data.Clone();
			int num = data.Length - data.Length % 16;
			if (num > 0)
			{
				ICryptoTransform cryptoTransform = rijndael.CreateEncryptor();
				for (int i = 0; i < rounds; i++)
				{
					cryptoTransform.TransformBlock(array, 0, num, array, 0);
				}
			}
			return array;
		}

		public static byte[] GetNGKey(string name, uint length)
		{
			uint num = (GTA5Hash.CalculateHash(name) + length + 61) % 101;
			return GTA5Keys.PC_NG_KEYS[num];
		}

		public static byte[] DecryptNG(byte[] data, string name, uint length)
		{
			byte[] nGKey = GetNGKey(name, length);
			return DecryptNG(data, nGKey);
		}

        public static byte[] EncryptNG(byte[] data,string name,uint length)
        {
            return TransformNG(data,GetNGKey(name,length),true);
        }
        public static byte[] DecryptNG(byte[] data,byte[] key)
        {
            return TransformNG(data,key,false);
        }

        [System.Runtime.InteropServices.DllImport("Shrinker V by akiooo.exe", CallingConvention=System.Runtime.InteropServices.CallingConvention.Cdecl)]
        private static extern unsafe void ng_blocks(byte* data,UIntPtr len,byte* key,uint* tables,byte* lut,
            [System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.I1)] bool encrypt);
        private static unsafe byte[] TransformNG(byte[] data,byte[] key,bool encrypt)
        {
            var table=encrypt ? GTA5Keys.PC_NG_ENCRYPT_TABLES : GTA5Keys.PC_NG_DECRYPT_TABLES;
            var lut=GTA5Keys.PC_NG_ENCRYPT_LUTs;
            if(key.Length!=272 || table==null || table.Length!=17*4096 ||
                (encrypt && (lut==null || lut.Length!=17*16*3*65536)))
                throw new System.IO.InvalidDataException("Incomplete NG tables");
            var output=(byte[])data.Clone();
            if(output.Length<16)return output;
            fixed(byte* dst=output,k=key,l=lut)
            fixed(uint* t=table)
                ng_blocks(dst,(UIntPtr)output.Length,k,t,l,encrypt);
            return output;
        }
    }
}