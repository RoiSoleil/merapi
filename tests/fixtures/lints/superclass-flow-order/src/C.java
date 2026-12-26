import java.util.Map;

class C extends D {
    Map c;

    void m(int k) {
        switch (k) {
            case 1:
                k = 2;
            case 2:
                k = 3;
        }
    }
}
