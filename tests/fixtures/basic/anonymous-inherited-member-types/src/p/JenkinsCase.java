package p;

class JenkinsCase {
    static String name() {
        BuildWrapper bw = new BuildWrapper() {
            @Override
            Environment setUp() {
                return new Environment() {
                    @Override
                    public String name() {
                        return "BuildWrapper.Environment";
                    }
                };
            }
        };
        return bw.setUp().name();
    }
}
