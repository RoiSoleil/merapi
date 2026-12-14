package castcheck;
import java.util.*;
class Q {
    static Object l(List<String> o) { return (String) o.get(0); }
    static <T> T id(T t) { return t; }
    static Object m(Object x) { return (String) Q.<String>id((String) x); }
    @SuppressWarnings("unchecked")
    public static void main(String[] a) {
        List raw = new ArrayList(); raw.add(1);
        try { l(raw); System.out.println("no CCE"); } catch (ClassCastException e) { System.out.println("CCE"); }
    }
}
