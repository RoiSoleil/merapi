import java.lang.invoke.*;
class A<U> {
  static <T> T f(MethodHandle h, Object o) throws Throwable {
    T a = (T) h.invoke(o);
    T b = (T) h.invokeExact();
    T c = (T) (h.invoke());
    java.util.List<String> l = (java.util.List<String>) h.invoke();
    Object z = (T) o;
    return (T) h.invoke(o);
  }
}
