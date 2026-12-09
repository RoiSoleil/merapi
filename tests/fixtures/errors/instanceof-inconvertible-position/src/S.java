class S {
    boolean m(Integer i, java.util.List<String> l) {
        return i instanceof String || (l) instanceof java.util.ArrayList<Integer> || l.get(0) instanceof Number;
    }
}
