import java.util.*;

public class K<X> {
    class Inner<Y> { }
    static class Nest<Y> { }

    void m() {
        String a = new Inner<>();
        String b = this.new Inner<>();
        String c = new Nest<>();
        String d = new ArrayList<>();
        String e = new K<String>().new Inner<>();
    }
}
