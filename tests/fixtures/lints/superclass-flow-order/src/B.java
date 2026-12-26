import java.util.Set;

class B {
    Set b;

    void m(int k) {
        switch (k) {
            case 1:
                k = 2;
            case 2:
                k = 3;
        }
    }
}
