import java.util.ArrayList;
import java.util.List;

public class Main {
    static class T {
        int value = 7;
    }

    static <T> void m(T p) {
        class L {
            static int z() {
                List<T> l = new ArrayList<T>();
                l.add(new T());
                return l.get(0).value;
            }
        }
        class M extends ArrayList<T> {
        }
        M list = new M();
        list.add(new Main.T());
        System.out.println(L.z() + " " + list.get(0).value + " " + p);
    }

    public static void main(String[] args) {
        m("p");
    }
}
