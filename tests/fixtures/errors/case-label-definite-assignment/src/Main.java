public class Main {
    void test(int x) {
        switch (x) {
            case 0:
                final int i = 3;
                break;
            case i:
                break;
        }
        final int j = 4;
        switch (x) {
            case j:
                break;
        }
    }
}
