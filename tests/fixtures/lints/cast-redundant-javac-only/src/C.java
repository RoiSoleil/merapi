import java.util.ArrayList;
import java.util.List;

public class C {
    static Object widen(String s) {
        Object a = (Object) s;
        return a;
    }

    static String same(String s) {
        String b = (String) s;
        String c = (String) (String) s;
        return b + c;
    }

    static long numeric(int i) {
        long l = (long) i;
        Integer boxed = (Integer) 1;
        return l + boxed;
    }

    static List<String> list() {
        List<String> l = (List<String>) new ArrayList<String>();
        return l;
    }
}
