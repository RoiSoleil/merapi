interface Numbers<T extends Number> {
}

interface Marker {
}

class Both implements Numbers<Integer>, Marker {
}

public class Main {
    public static void main(String[] args) {
        Object both = new Both();
        Object first = (Numbers<String> & Marker) both;
        Object second = (Marker & Numbers<String>) both;
        System.out.println(first == second);
    }
}
