using System.IO;

namespace GameFormats.Files
{
	public class CryptoIO
	{
		public static byte[][] ReadNgKeys(byte[] data)
		{
			DataReader dataReader = new DataReader(new MemoryStream(data));
			byte[][] array = new byte[101][];
			for (int i = 0; i < 101; i++)
			{
				array[i] = dataReader.ReadBytes(272);
			}
			return array;
		}

        public static uint[] ReadNgTables(byte[] data)
        {
            if (data.Length != 17 * 4096 * 4) throw new InvalidDataException("Invalid table length.");
            var words = new uint[17 * 4096];
            System.Buffer.BlockCopy(data,0,words,0,data.Length);
            return words;
        }
    }
}