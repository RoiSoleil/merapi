import java.io.IOException;
interface A {
  Object clone() throws IOException;
  void finalize() throws Exception, Error;
  interface B { int clone() throws CloneNotSupportedException; }
}
