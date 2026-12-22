interface Action {
    Object run(String s);
}

class Base<T> {
    public String run(T t) {
        return "Base " + t;
    }
}

class Middle<X> extends Base<String> {
}

class Main extends Middle implements Action {
    public static void main(String[] args) {
        Action action = new Main();
        System.out.println(action.run("x"));
    }
}
