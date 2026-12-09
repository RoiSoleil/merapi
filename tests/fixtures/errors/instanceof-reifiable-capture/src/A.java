import java.util.List;
class A {
    void m(Object o, List<?> q) {
        boolean a = o instanceof List<String>;
        boolean b = q instanceof List<?>;
        boolean x = q instanceof List<Integer>;
        boolean c = q instanceof java.util.ArrayList<String>;
        boolean y = o instanceof List<String>;
        boolean z = q instanceof String;
    }
}
