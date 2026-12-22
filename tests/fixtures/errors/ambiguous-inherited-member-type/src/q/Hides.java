package q;

public class Hides extends p.Both {
    static class T {
        static int K = 3;
    }

    T field;
    int k = T.K + Hides.T.K;
}
