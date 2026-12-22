interface Action {
    Object run(String s);
}

abstract class Twice<T> {
    public static String run(String s) {
        return "static " + s;
    }

    public String run(T t) {
        return "instance " + t;
    }
}

class Main extends Twice<String> implements Action {
    public static void main(String[] args) {
        Action action = new Main();
        System.out.println(action.run("x"));
    }
}
