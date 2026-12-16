<?php
// Installed once and pinned on VM105; release JSON is data, never executable PHP.
require 'vendor/autoload.php';
$app = require 'bootstrap/app.php';
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();
const CLOUD_SERVICE_UUID = 'hhnstqoaveei5fqx1r3l8yfy';

function validPin(string $component, mixed $pin): bool {
    return is_string($pin) && preg_match('/^ghcr\.io\/deepria\/cloud-deepria-'.$component.'@sha256:[0-9a-f]{64}$/D', $pin);
}
function inspectCompose(string $raw): array {
    $config = parseDockerComposeYaml($raw);
    $services = $config['services'] ?? [];
    $names = array_keys($services); sort($names);
    if ($names !== ['api','tusd','verify-uploads','web']) throw new LogicException('Unexpected components');
    $pins = ['api_image'=>$services['api']['image'] ?? '', 'web_image'=>$services['web']['image'] ?? ''];
    if (!validPin('api',$pins['api_image']) || !validPin('web',$pins['web_image']) || ($services['verify-uploads']['image'] ?? '') !== $pins['api_image']) throw new LogicException('Unexpected image pins');
    if (($services['tusd']['image'] ?? '') !== 'tusproject/tusd:v2.10.1@sha256:7b1c552a8b42f4b36cb01f2a3bd49f82ab078b2eefd191459e716141dd50376c') throw new LogicException('Unexpected tusd image');
    if (($services['verify-uploads']['user'] ?? '') !== '1000:1000') throw new LogicException('Unexpected worker identity');
    if (!empty($services['api']['volumes']) || empty($config['volumes']['uploads-data']['external']) || ($config['volumes']['uploads-data']['name'] ?? '') !== 'cloud-deepria-uploads') throw new LogicException('Unexpected volume');
    foreach (['web','tusd','verify-uploads'] as $name) {
        $mounts = $services[$name]['volumes'] ?? [];
        if (count($mounts)!==1) throw new LogicException('Unexpected mounts');
        $mount = $mounts[0];
        if (($mount['type'] ?? '')!=='volume' || ($mount['source'] ?? '')!=='uploads-data' || ($mount['target'] ?? '')!=='/srv/tusd-data' || ($mount['volume']['subpath'] ?? '')!=='deepria-cloud/uploads' || (bool)($mount['read_only'] ?? false)!==($name==='web')) throw new LogicException('Unexpected mount access');
    }
    $normalized = preg_replace('/ghcr\.io\/deepria\/cloud-deepria-(api|web)@sha256:[0-9a-f]{64}/', 'ghcr.io/deepria/cloud-deepria-${1}@PIN', $raw);
    return ['pins'=>$pins, 'compose_contract'=>hash('sha256',$normalized)];
}
function isBusy(): bool {
    return Spatie\Activitylog\Models\Activity::where('properties->type_uuid',CLOUD_SERVICE_UUID)->whereIn('properties->status',['queued','in_progress'])->exists();
}
try {
    $input=json_decode(getenv('CLOUD_CD_REQUEST'),true,16,JSON_THROW_ON_ERROR);
    $operation=$input['operation'] ?? '';
    if ($operation==='status') {
        $id=(string)($input['activity'] ?? '');
        if (!preg_match('/^[1-9][0-9]*$/D',$id)) throw new InvalidArgumentException('Invalid activity');
        $activity=Spatie\Activitylog\Models\Activity::findOrFail((int)$id);
        if ($activity->properties->get('type_uuid')!==CLOUD_SERVICE_UUID) throw new LogicException('Foreign activity');
        echo json_encode(['activity'=>(int)$id,'status'=>$activity->properties->get('status')],JSON_THROW_ON_ERROR),PHP_EOL;exit;
    }
    if (!function_exists('validateDockerComposeForInjection') || !class_exists('App\\Actions\\Service\\StartService') || !method_exists('App\\Models\\Service','ensureDockerComposeAccepted')) throw new LogicException('Unsupported Coolify integration');
    $service=App\Models\Service::where('uuid',CLOUD_SERVICE_UUID)->firstOrFail();
    $raw=$service->docker_compose_raw;
    $snapshot=inspectCompose($raw);
    if ($operation==='inspect') {echo json_encode($snapshot+['busy'=>isBusy()],JSON_THROW_ON_ERROR),PHP_EOL;exit;}
    if ($operation!=='deploy' || !validPin('api',$input['pins']['api_image'] ?? null) || !validPin('web',$input['pins']['web_image'] ?? null)) throw new InvalidArgumentException('Invalid request');
    if (($input['expected_pins'] ?? null)!==$snapshot['pins'] || ($input['compose_contract'] ?? '')!==$snapshot['compose_contract'] || isBusy()) throw new LogicException('Baseline changed or active deployment');
    $replacement=$raw;
    foreach (['api','web'] as $component) {
        $replacement=str_replace($snapshot['pins'][$component.'_image'],$input['pins'][$component.'_image'],$replacement,$count);
        if ($count<1 || $count>($component==='api'?2:1)) throw new LogicException('Unexpected image occurrence count');
    }
    $next=inspectCompose($replacement);
    if ($next['pins']!==$input['pins'] || $next['compose_contract']!==$snapshot['compose_contract']) throw new LogicException('Change exceeds image pins');
    validateDockerComposeForInjection($replacement);
    Illuminate\Support\Facades\DB::transaction(function () use ($service,$raw,$replacement) {
        $locked=App\Models\Service::whereKey($service->id)->lockForUpdate()->firstOrFail();
        if ($locked->docker_compose_raw!==$raw) throw new LogicException('Concurrent Compose edit');
        $locked->docker_compose_raw=$replacement;$locked->save();$locked->parse();$locked->ensureDockerComposeAccepted();
    });
    $service->refresh();
    $activity=App\Actions\Service\StartService::run($service);
    echo json_encode(['activity'=>$activity->id],JSON_THROW_ON_ERROR),PHP_EOL;
} catch (Throwable $error) {
    $known=['Unexpected components','Unexpected image pins','Unexpected tusd image','Unexpected worker identity','Unexpected volume','Unexpected mounts','Unexpected mount access','Invalid activity','Foreign activity','Unsupported Coolify integration','Invalid request','Baseline changed or active deployment','Unexpected image occurrence count','Change exceeds image pins','Concurrent Compose edit'];
    $reason=in_array($error->getMessage(),$known,true)?$error->getMessage():'Internal Coolify helper error';
    fwrite(STDERR,'Cloud CD guard: '.$reason.PHP_EOL);exit(1);
}
