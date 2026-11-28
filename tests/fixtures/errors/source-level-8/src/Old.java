public class Old {
    String t = """
        x
        """;
    int y = ;
    record R(int a) {}
    record Q() {}
    sealed interface S permits F {}
    final class F implements S {}
    interface I {
        private void p() {}
        private static void q() {}
    }
    int g(int x) {
        switch (x) {
            case 1 /* c */ , 2: return 0;
            default: return 1;
        }
    }
}
