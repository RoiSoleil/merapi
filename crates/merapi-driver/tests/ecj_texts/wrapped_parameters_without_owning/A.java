import java.io.*;
class A {
  static byte[] m(InputStream in) throws IOException {
    byte[] b = new byte[2];
    new DataInputStream(in).readFully(b);
    return b;
  }
  static void n(String s) throws IOException {
    new DataInputStream(new FileInputStream(s)).read();
  }
}
