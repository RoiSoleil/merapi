public class Main {
    static final int SHARED = 1;
    final int value = 2;

    int m(int x) {
        switch (x) {
            case this.SHARED:
                return 1;
            case this.value:
                return 2;
            default:
                return 3;
        }
    }
}
