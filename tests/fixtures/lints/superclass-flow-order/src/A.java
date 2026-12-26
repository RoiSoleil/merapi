import java.util.List;

class A extends C {
    List a;

    void m(int k) {
        switch (k) {
            case 1:
                k = 2;
            case 2:
                k = 3;
        }
    }
}
