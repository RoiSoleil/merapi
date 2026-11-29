public class E {
    interface I {
        int C = 1;

        static int si() {
            return 2;
        }
    }

    static <T extends I> int viaInterface() {
        return T.C + T.si();
    }
}
