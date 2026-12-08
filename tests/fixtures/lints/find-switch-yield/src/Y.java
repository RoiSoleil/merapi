import java.util.*;

class Y {
    int m(int i) {
        return switch (i) {
            case 0 -> {
                if (new ArrayList<String>().isEmpty()) yield 1;
                yield 2;
            }
            default -> {
                while (new ArrayList<String>().isEmpty()) { yield 3; }
                List<String> l = new ArrayList<String>();
                yield l.size();
            }
        };
    }
}
