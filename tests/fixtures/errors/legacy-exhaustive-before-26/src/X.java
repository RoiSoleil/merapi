public class X {
    enum E { A, B, C }

    sealed interface S permits P, Q {}
    record P() implements S {}
    record Q() implements S {}

    int pick(E e) {
        return switch (e) {
            case A -> 1;
        };
    }

    void statement(S s) {
        switch (s) {
            case P p -> System.out.println(p);
        }
    }
}
