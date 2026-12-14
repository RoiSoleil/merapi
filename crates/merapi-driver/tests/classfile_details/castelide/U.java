package castelide;
import java.util.*;
class U {
    Object a() { return (String) null; }
    Object b(String[] s) { return (Object[]) s; }
    Object c(String[] s) { return (Cloneable) s; }
    Object d(String[][] s) { return (Object[][]) s; }
    Object e(Object[][] s) { return (Object[]) s; }
    Object f(String[][] s) { return (Object[]) s; }
    Object g(int[] s) { return (Object) s; }
    Object h(String s) { return (Comparable<String>) s; }
    Object k(ArrayList<String> l) { return (List<String>) l; }
    Object l(ArrayList<String> l) { return (Collection) l; }
    <T extends CharSequence> Object m(T t) { return (CharSequence) t; }
    <T extends CharSequence> Object n(T t) { return (T) t; }
    <T> Object p(T[] t) { return (Object[]) t; }
    Object q(String s) { return (String) s; }
    Object r(StringBuilder s) { return (CharSequence) (Object) s; }
    Object s(Object o) { return (Object) null; }
}
