import java.lang.invoke.MethodHandle;

class T {
  Object f(MethodHandle mh) throws Throwable {
    return (Unknwn) mh.invokeExact();
  }

  int g(MethodHandle mh) throws Throwable {
    String s = (String) mh.invokeExact(1);
    return (int) mh.invoke(s);
  }
}
