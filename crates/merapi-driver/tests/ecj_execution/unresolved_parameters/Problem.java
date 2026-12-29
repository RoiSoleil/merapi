import java.util.List;

public class Problem {
    a.B<String> field;
    List<a.B<String>> nested;
    int kept;

    void parameter(a.B<String> x) {
    }

    void argument(List<a.B<String>> x) {
    }

    void bound(List<? extends a.B<String>> x) {
    }

    void array(int i, a.B<String>[] x) {
    }

    a.B<String> result() {
        return null;
    }

    void local() {
        a.B<String> x = null;
    }

    void none(int i) {
    }
}
