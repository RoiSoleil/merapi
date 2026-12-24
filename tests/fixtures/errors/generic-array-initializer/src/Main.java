import java.util.List;
import java.util.function.Consumer;

class Main {
    List<String>[] a = { null };
    List<String>[][] b = { { null }, null };
    Consumer<? super Integer>[] c = {};
    List<?>[] d = { null };
    List[] e = { null };

    <T> void m() {
        T[] t = { null };
        List<String>[] l = { zz };
        Object o = new List<String>[] { null };
    }
}
