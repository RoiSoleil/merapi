interface I {
  <P extends Exception> Object m() throws P;
}
interface J {
  <Q extends Exception> String m() throws Exception;
}
interface G extends I, J {}
public class X {
  int var;
  G g1 = () -> {
      throw new Exception();
  };
}
